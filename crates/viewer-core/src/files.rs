//! The file calls ewe Viewer's views make (`commands.rs` of the Tauri Viewer,
//! without Tauri): stat, the pictures beside a picture, a picture's info, the
//! Trash, web links, the wallpaper, the clipboard, saving bytes, the recent
//! documents, the app's JSON stores. Every function blocks: run it on a worker.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

use crate::comics;
use crate::kinds::extension;

/// What the start screen lists from `recently-used.xbel` (and 0.8's own list).
pub const VIEWABLE: &[&str] = &[
    "pdf", "epub", "cbz", "cbr", "cb7", "cbt", "md", "markdown", "txt", "rst", "log", "csv", "tsv",
    "json", "xml", "yaml", "yml", "toml", "ini", "conf", "cfg", "sh", "py", "js", "ts", "tsx",
    "jsx", "rs", "go", "c", "h", "cpp", "hpp", "java", "kt", "swift", "lua", "qml", "php", "rb",
    "sql", "css", "scss", "html", "htm", "svg", "docx", "xlsx", "xlsm", "ods", "odt", "pptx",
    "doc", "rtf", "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "tif", "tiff", "ico", "heic",
    "heif", "jxl",
];

/// The pictures ←/→ steps through.
pub const IMAGES: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "tif", "tiff", "ico", "heic", "heif",
    "jxl", "svg",
];

/// Only absolute paths, never a NUL.
pub fn absolute(path: &str) -> Result<PathBuf, String> {
    if !path.starts_with('/') || path.contains('\0') {
        return Err("not an absolute path".into());
    }
    Ok(PathBuf::from(path))
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileStat {
    pub path: String,
    pub name: String,
    pub size: u64,
    /// ms since the epoch
    pub modified: i64,
    /// a regular file is there
    pub exists: bool,
}

pub fn stat(path: &Path) -> FileStat {
    let meta = std::fs::metadata(path).ok();
    FileStat {
        path: path.to_string_lossy().into_owned(),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
        modified: meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0),
        exists: meta.is_some_and(|m| m.is_file()),
    }
}

/// The pictures in the file's folder, in natural order (for ←/→ stepping).
pub fn folder_images(file: &Path) -> Result<Vec<PathBuf>, String> {
    let dir = file.parent().ok_or("no folder")?;
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().map(|t| !t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.') && IMAGES.contains(&extension(Path::new(n)).as_str()))
        .collect();
    names.sort_by(|a, b| comics::natural_cmp(a, b));
    Ok(names.into_iter().map(|n| dir.join(n)).collect())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    pub stat: FileStat,
    pub exif: Option<ewe_app_core::exif::ExifInfo>,
}

pub fn image_info(file: &Path) -> ImageInfo {
    ImageInfo {
        stat: stat(file),
        exif: ewe_app_core::exif::read(file),
    }
}

/// Move a file to the Trash through GIO (so Files' Trash place and Undo see it).
pub fn trash(file: &Path) -> Result<(), String> {
    use gio::prelude::*;
    gio::File::for_path(file)
        .trash(None::<&gio::Cancellable>)
        .map_err(|e| e.to_string())
}

/// Whether a link may leave the Viewer: web and mail only.
pub fn is_external(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
}

/// Open an http(s)/mailto URL with the default app (links in PDFs, Markdown, books).
pub fn open_external(url: &str) -> Result<(), String> {
    if !is_external(url) {
        return Err("only web and mail links open outside".into());
    }
    gio::AppInfo::launch_default_for_uri(url, None::<&gio::AppLaunchContext>)
        .map_err(|e| e.to_string())
}

/// Exactly what Nemo's "Set as Wallpaper" action runs: `ewe-conf` writes
/// `desktop.wallpapers.default` (the only writer of ewe.conf), then the
/// Hyprland wallpaper script redraws.
pub fn set_wallpaper(file: &Path) -> Result<(), String> {
    if !file.is_file() {
        return Err("That picture is not there any more.".into());
    }
    let value = serde_json::to_string(&file.to_string_lossy()).map_err(|e| e.to_string())?;
    let status = Command::new("ewe-conf")
        .args(["set", "desktop.wallpapers.default", &value])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("ewe-conf: {e}"))?;
    if !status.success() {
        return Err("ewe-conf could not save the wallpaper.".into());
    }
    let script = ewe_app_core::xdg::config_home().join("hypr/scripts/wallpaper.sh");
    let _ = Command::new(script)
        .arg("--reapply")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    Ok(())
}

/// Put a picture on the Wayland clipboard (`wl-copy` keeps serving it after we quit).
pub fn copy_image(file: &Path, mime: &str) -> Result<(), String> {
    if !mime.starts_with("image/") || mime.contains(char::is_whitespace) {
        return Err("not a picture type".into());
    }
    let input = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let status = Command::new("wl-copy")
        .args(["--type", mime])
        .stdin(Stdio::from(input))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("wl-copy: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("wl-copy could not take the picture.".into())
    }
}

/// Write `bytes` to `file` (Save a copy).
pub fn save_bytes(file: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(file, bytes).map_err(|e| e.to_string())
}

/// Write a file whole: a temp file beside it, then a rename; 0600.
pub fn write_private_atomic(file: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let dir = file.parent().ok_or("no parent")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        file.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut f, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, file).map_err(|e| e.to_string())
}

/// `$XDG_DATA_HOME/ewe-viewer/<name>.json` (the Tauri Viewer's stores).
pub fn data_file(name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
        return Err("bad store name".into());
    }
    Ok(ewe_app_core::xdg::data_home()
        .join("ewe-viewer")
        .join(format!("{name}.json")))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentDoc {
    pub path: String,
    pub name: String,
    pub mime: Option<String>,
    /// ms since the epoch (when it was last opened)
    pub opened: i64,
    pub size: u64,
}

/// Documents from `recently-used.xbel` that still exist and the Viewer can
/// show, newest first, at most `limit`.
pub fn recent_documents(limit: usize) -> Vec<RecentDoc> {
    let text = std::fs::read_to_string(ewe_app_core::recent::xbel_path()).unwrap_or_default();
    recent_from(&text, limit)
}

pub fn recent_from(xbel: &str, limit: usize) -> Vec<RecentDoc> {
    let mut docs: Vec<RecentDoc> = ewe_app_core::recent::parse(xbel)
        .into_iter()
        .filter_map(|b| {
            let rest = b.href.strip_prefix("file://")?;
            let path = percent_encoding::percent_decode_str(rest)
                .decode_utf8()
                .ok()?
                .into_owned();
            let p = Path::new(&path);
            if !VIEWABLE.contains(&extension(p).as_str()) {
                return None;
            }
            let st = stat(p);
            if !st.exists {
                return None;
            }
            let opened = chrono::DateTime::parse_from_rfc3339(&b.modified)
                .or_else(|_| chrono::DateTime::parse_from_rfc3339(&b.visited))
                .map(|d| d.timestamp_millis())
                .unwrap_or(0);
            Some(RecentDoc {
                path,
                name: st.name,
                mime: b.mime,
                opened,
                size: st.size,
            })
        })
        .collect();
    docs.sort_by_key(|d| std::cmp::Reverse(d.opened));
    docs.truncate(limit.min(200));
    docs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_pictures_in_natural_order() {
        let d = tempfile::tempdir().unwrap();
        for n in ["b10.jpg", "b2.png", ".hidden.png", "notes.txt", "a.HEIC"] {
            std::fs::write(d.path().join(n), b"x").unwrap();
        }
        let list = folder_images(&d.path().join("b2.png")).unwrap();
        let names: Vec<_> = list
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.HEIC", "b2.png", "b10.jpg"]);
    }

    #[test]
    fn recents_that_exist_and_can_be_shown() {
        let d = tempfile::tempdir().unwrap();
        let pdf = d.path().join("a b.pdf");
        std::fs::write(&pdf, b"%PDF").unwrap();
        let enc = pdf.to_string_lossy().replace(' ', "%20");
        let xbel = format!(
            r#"<?xml version="1.0"?><xbel version="1.0"><bookmark href="file://{enc}" added="2026-12-01T10:00:00Z" modified="2026-12-01T10:00:00Z" visited="2026-12-01T10:00:00Z"></bookmark><bookmark href="file:///gone.pdf" added="2026-12-02T10:00:00Z" modified="2026-12-02T10:00:00Z" visited="2026-12-02T10:00:00Z"></bookmark></xbel>"#
        );
        let list = recent_from(&xbel, 24);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "a b.pdf");
        assert!(list[0].opened > 0);
        assert!(is_external("HTTPS://x") && !is_external("file:///etc/passwd"));
    }
}
