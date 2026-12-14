//! Where you left off, per file (`lib/memory.ts`): page / zoom / mode / rotation
//! for PDFs, a CFI for books, a page for comics, a scroll fraction for text, the
//! encoding chosen for a text — kept in `$XDG_DATA_HOME/ewe-viewer/positions.json`,
//! the file the Tauri Viewer wrote (the port reads and writes the same one).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Keep at most this many files; the oldest go first.
pub const MAX_REMEMBERED: usize = 500;

/// One file's place. Absent fields keep what was saved before ([`Memory::remember`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Position {
    /// 1-based page (PDF, comic)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// "page-width", "page-fit", "auto", "page-actual" or a number as a string
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<String>,
    /// "continuous" | "single" | "two" for PDFs; "paged" | "scrolled" for books
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// degrees
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<u32>,
    /// a book's place (EPUB CFI)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cfi: Option<String>,
    /// 0–1 scroll fraction for long text
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll: Option<f64>,
    /// text: the encoding chosen ("auto" = detected)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// ms since the epoch, when it was last saved
    #[serde(default)]
    pub at: i64,
}

/// The whole file: `{"version":1,"files":{…}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub version: u32,
    pub files: BTreeMap<String, Position>,
}

/// An empty memory is a version-1 one: a derived default (version 0) would be
/// written out and then refused by the next start, losing every place.
impl Default for Memory {
    fn default() -> Memory {
        Memory::new()
    }
}

impl Memory {
    pub fn new() -> Memory {
        Memory {
            version: 1,
            files: BTreeMap::new(),
        }
    }

    /// What `positions.json` holds; a missing or unreadable file is an empty memory.
    pub fn from_json(value: &[u8]) -> Memory {
        match serde_json::from_slice::<Memory>(value) {
            Ok(m) if m.version == 1 => m,
            _ => Memory::new(),
        }
    }

    pub fn position(&self, path: &Path) -> Option<&Position> {
        self.files.get(path.to_string_lossy().as_ref())
    }

    /// Merge `p` over what was saved for `path` (a view that only knows the
    /// page keeps the saved zoom), stamped `now`; trimmed to [`MAX_REMEMBERED`].
    pub fn remember(&mut self, path: &Path, p: Position, now: i64) {
        let key = path.to_string_lossy().into_owned();
        let old = self.files.remove(&key).unwrap_or_default();
        let merged = Position {
            page: p.page.or(old.page),
            zoom: p.zoom.or(old.zoom),
            mode: p.mode.or(old.mode),
            rotation: p.rotation.or(old.rotation),
            cfi: p.cfi.or(old.cfi),
            scroll: p.scroll.or(old.scroll),
            encoding: p.encoding.or(old.encoding),
            at: now,
        };
        self.files.insert(key, merged);
        if self.files.len() > MAX_REMEMBERED {
            let mut ages: Vec<(i64, String)> =
                self.files.iter().map(|(k, v)| (v.at, k.clone())).collect();
            ages.sort();
            for (_, k) in ages.into_iter().take(self.files.len() - MAX_REMEMBERED) {
                self.files.remove(&k);
            }
        }
    }

    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
}

/// `$XDG_DATA_HOME/ewe-viewer/positions.json`.
pub fn file() -> PathBuf {
    ewe_app_core::xdg::data_home()
        .join("ewe-viewer")
        .join("positions.json")
}

/// Read the memory (on a worker).
pub fn load() -> Memory {
    load_from(&file())
}

/// Read the memory from `path`; a missing file is an empty memory that the
/// next start reads back.
pub fn load_from(path: &Path) -> Memory {
    std::fs::read(path)
        .map(|b| Memory::from_json(&b))
        .unwrap_or_else(|_| Memory::new())
}

/// Write it whole, atomically, 0600 (on a worker).
pub fn save(memory: &Memory) -> Result<(), String> {
    crate::files::write_private_atomic(&file(), &memory.to_json())
}

/// The zoom values worth saving: the named fits and numbers from 10 % to 1000 %.
pub fn sanitize_zoom(zoom: &str) -> Option<String> {
    match zoom {
        "page-width" | "page-fit" | "auto" | "page-actual" => Some(zoom.to_string()),
        _ => {
            let n: f64 = zoom.parse().ok()?;
            (n.is_finite() && (0.1..=10.0).contains(&n))
                .then(|| format!("{}", (n * 1000.0).round() / 1000.0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_start_without_the_file_keeps_its_places_across_a_restart() {
        // the books slice's report: no positions.json → a version-0 memory → saved →
        // refused by the next start, so every remembered place was lost
        let dir = tempfile::tempdir().expect("a temp dir");
        let file = dir.path().join("positions.json");
        let mut m = load_from(&file);
        assert_eq!(m.version, 1);
        assert_eq!(Memory::default(), Memory::new());
        m.remember(
            Path::new("/b.epub"),
            Position {
                cfi: Some("epubcfi(/6/4!/4/2)".into()),
                ..Default::default()
            },
            1,
        );
        std::fs::write(&file, m.to_json()).expect("written");
        let again = load_from(&file);
        assert_eq!(
            again
                .position(Path::new("/b.epub"))
                .and_then(|p| p.cfi.clone()),
            Some("epubcfi(/6/4!/4/2)".into())
        );
    }

    #[test]
    fn merges_trims_and_reads_the_old_file() {
        let old = br#"{"version":1,"files":{"/a.pdf":{"page":3,"zoom":"page-fit","mode":"two","rotation":90,"at":5}}}"#;
        let mut m = Memory::from_json(old);
        assert_eq!(m.position(Path::new("/a.pdf")).unwrap().page, Some(3));
        m.remember(
            Path::new("/a.pdf"),
            Position {
                page: Some(7),
                ..Default::default()
            },
            10,
        );
        let p = m.position(Path::new("/a.pdf")).unwrap();
        assert_eq!(
            (p.page, p.zoom.as_deref(), p.at),
            (Some(7), Some("page-fit"), 10)
        );
        for i in 0..MAX_REMEMBERED + 3 {
            m.remember(
                Path::new(&format!("/f{i}")),
                Position::default(),
                100 + i as i64,
            );
        }
        assert_eq!(m.files.len(), MAX_REMEMBERED);
        assert!(
            m.position(Path::new("/a.pdf")).is_none(),
            "the oldest went first"
        );
        let back = Memory::from_json(&m.to_json());
        assert_eq!(back, m);
        assert_eq!(Memory::from_json(b"[]"), Memory::new());
        assert!(
            String::from_utf8(m.to_json())
                .unwrap()
                .starts_with("{\"version\":1")
        );
    }

    #[test]
    fn zooms_worth_saving() {
        assert_eq!(sanitize_zoom("page-width").as_deref(), Some("page-width"));
        assert_eq!(sanitize_zoom("1.23456").as_deref(), Some("1.235"));
        assert_eq!(sanitize_zoom("1").as_deref(), Some("1"));
        assert_eq!(sanitize_zoom("40"), None);
        assert_eq!(sanitize_zoom("x"), None);
    }
}
