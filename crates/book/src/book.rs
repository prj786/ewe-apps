//! A book opened: what it says about itself ([`Info`]: title, author, the
//! sections in reading order with their sizes, the contents) and where its
//! files are ([`Store`]: the EPUB's zip, or an FB2 turned into XHTML in
//! memory). Nothing here draws; [`crate::Reader`] lays the sections out.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// The most a single file of a book may unpack to (a zip bomb stops here).
pub const MAX_ENTRY: u64 = 64 * 1024 * 1024;

/// The scheme the sections are read under: `book://book/OEBPS/c1.xhtml`.
/// Relative links resolve inside it and the gate answers only it and `data:`.
pub const ORIGIN: &str = "book://book/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Epub,
    Fb2,
}

/// A section's markup: XHTML (parsed as XML) or HTML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Markup {
    Xhtml,
    Html,
}

/// One section of the spine (a chapter, usually).
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// Its path in the book (`OEBPS/c1.xhtml`), percent-decoded.
    pub path: String,
    pub markup: Markup,
    /// Bytes, as foliate counts them for the progress (`linear="no"` counts 0).
    pub size: u64,
    pub linear: bool,
    /// The spine item's own `id` (a CFI's assertion), if it has one.
    pub itemref_id: Option<String>,
}

/// An entry of the contents.
#[derive(Debug, Clone, PartialEq)]
pub struct TocItem {
    pub label: String,
    /// The section it opens and the fragment in it (`None`: no link).
    pub target: Option<(usize, Option<String>)>,
    pub children: Vec<TocItem>,
}

/// What the window shows of a book.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub format: Format,
    pub title: Option<String>,
    /// Authors joined with ", " (`authorOf`).
    pub author: Option<String>,
    pub language: Option<String>,
    /// `page-progression-direction="rtl"`.
    pub rtl: bool,
    pub sections: Vec<Section>,
    pub toc: Vec<TocItem>,
    /// The spine's place among the package's elements (`/6` in a CFI).
    pub spine_step: u32,
    /// FB2: every `id` and the section it is in (a note's link names only the id).
    pub ids: HashMap<String, usize>,
}

impl Info {
    /// The section at `path` (percent-decoded, no fragment).
    pub fn section_of(&self, path: &str) -> Option<usize> {
        self.sections.iter().position(|s| s.path == path)
    }

    /// The URL a section is read under.
    pub fn url_of(&self, section: usize) -> Option<url::Url> {
        let s = self.sections.get(section)?;
        url_for(&s.path)
    }

    /// Every entry of the contents, depth first, with its depth.
    pub fn toc_flat(&self) -> Vec<(usize, &TocItem)> {
        fn walk<'a>(items: &'a [TocItem], depth: usize, out: &mut Vec<(usize, &'a TocItem)>) {
            for i in items {
                out.push((depth, i));
                walk(&i.children, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.toc, 0, &mut out);
        out
    }
}

/// `book://book/<path>` with each segment percent-encoded.
pub fn url_for(path: &str) -> Option<url::Url> {
    const SEGMENT: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS
        .add(b' ')
        .add(b'"')
        .add(b'#')
        .add(b'%')
        .add(b'<')
        .add(b'>')
        .add(b'?')
        .add(b'`')
        .add(b'{')
        .add(b'}');
    let enc: Vec<String> = path
        .split('/')
        .map(|s| percent_encoding::utf8_percent_encode(s, SEGMENT).to_string())
        .collect();
    url::Url::parse(&format!("{ORIGIN}{}", enc.join("/"))).ok()
}

/// The book path a `book://` URL names (percent-decoded), if it is one.
pub fn path_of(url: &url::Url) -> Option<String> {
    if url.scheme() != "book" || url.host_str() != Some("book") {
        return None;
    }
    let p = url.path().trim_start_matches('/');
    Some(
        percent_encoding::percent_decode_str(p)
            .decode_utf8_lossy()
            .into_owned(),
    )
}

/// Resolve `href` (as written in the file at `base`, both book paths) to a
/// book path and its fragment; `None` for a link that leaves the book.
pub fn resolve(base: &str, href: &str) -> Option<(String, Option<String>)> {
    let base = url_for(base)?;
    let u = base.join(href.trim()).ok()?;
    let path = path_of(&u)?;
    Some((path, u.fragment().map(percent_decode)))
}

pub fn percent_decode(s: &str) -> String {
    percent_encoding::percent_decode_str(s)
        .decode_utf8_lossy()
        .into_owned()
}

/// Where a book's files are.
pub enum Store {
    Zip(Mutex<zip::ZipArchive<File>>),
    Memory(HashMap<String, Arc<Vec<u8>>>),
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Store::Zip(_) => f.write_str("Store::Zip"),
            Store::Memory(m) => write!(f, "Store::Memory({} files)", m.len()),
        }
    }
}

impl Store {
    /// A file of the book, whole (at most [`MAX_ENTRY`] bytes).
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        match self {
            Store::Memory(m) => m.get(path).map(|b| b.as_ref().clone()),
            Store::Zip(z) => {
                let mut z = z.lock().unwrap_or_else(|e| e.into_inner());
                let f = z.by_name(path).ok()?;
                if f.size() > MAX_ENTRY {
                    return None;
                }
                let mut out = Vec::with_capacity(f.size() as usize);
                f.take(MAX_ENTRY).read_to_end(&mut out).ok()?;
                Some(out)
            }
        }
    }

    /// A file's unpacked size.
    pub fn size(&self, path: &str) -> Option<u64> {
        match self {
            Store::Memory(m) => m.get(path).map(|b| b.len() as u64),
            Store::Zip(z) => {
                let mut z = z.lock().unwrap_or_else(|e| e.into_inner());
                z.by_name(path).ok().map(|f| f.size())
            }
        }
    }
}

/// Why a book did not open.
#[derive(Debug, Clone, PartialEq)]
pub enum OpenError {
    /// A Kindle book (MOBI, AZW3, KF8): not read here.
    Kindle,
    /// The file could not be read.
    Io(String),
    /// It is not a book this reader knows, or it is damaged; the words say what.
    Damaged(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Kindle => f.write_str("Kindle books (MOBI, AZW3) cannot be shown here."),
            OpenError::Io(e) | OpenError::Damaged(e) => f.write_str(e),
        }
    }
}

/// A font the book obfuscated (EPUB OCF): the key and how many bytes it covers.
#[derive(Debug, Clone)]
pub struct Obfuscated {
    pub key: Vec<u8>,
    pub length: usize,
}

/// An opened book.
#[derive(Debug)]
pub struct Book {
    pub info: Info,
    pub store: Arc<Store>,
    /// Fonts to un-obfuscate, by book path.
    pub fonts: HashMap<String, Obfuscated>,
}

impl Book {
    /// Open the book at `path`: EPUB (a zip with `META-INF/container.xml`),
    /// FB2 (`<FictionBook>`); a Kindle book says so.
    pub fn open(path: &Path) -> Result<Book, OpenError> {
        let mut f = File::open(path).map_err(|e| OpenError::Io(e.to_string()))?;
        let mut head = [0u8; 80];
        let n = read_up_to(&mut f, &mut head).map_err(|e| OpenError::Io(e.to_string()))?;
        let head = &head[..n];
        if head.len() >= 68 && (&head[60..68] == b"BOOKMOBI" || &head[60..68] == b"TEXtREAd") {
            return Err(OpenError::Kindle);
        }
        if head.starts_with(b"PK") {
            let f = File::open(path).map_err(|e| OpenError::Io(e.to_string()))?;
            return crate::epub::open(f);
        }
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(ext.as_str(), "mobi" | "azw" | "azw3" | "kf8" | "prc") {
            return Err(OpenError::Kindle);
        }
        let meta = std::fs::metadata(path).map_err(|e| OpenError::Io(e.to_string()))?;
        if meta.len() > 4 * MAX_ENTRY {
            return Err(OpenError::Damaged("This book is too large to open.".into()));
        }
        let bytes = std::fs::read(path).map_err(|e| OpenError::Io(e.to_string()))?;
        crate::fb2::open(&bytes)
    }
}

fn read_up_to(f: &mut File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hrefs_resolve_inside_the_book_and_nowhere_else() {
        assert_eq!(
            resolve("OEBPS/text/c1.xhtml", "../images/a%20b.png"),
            Some(("OEBPS/images/a b.png".into(), None))
        );
        assert_eq!(
            resolve("OEBPS/c1.xhtml", "c2.xhtml#n%C3%A9"),
            Some(("OEBPS/c2.xhtml".into(), Some("né".into())))
        );
        assert_eq!(
            resolve("OEBPS/c1.xhtml", "#top"),
            Some(("OEBPS/c1.xhtml".into(), Some("top".into())))
        );
        assert_eq!(resolve("OEBPS/c1.xhtml", "https://example.org/x"), None);
        assert_eq!(
            resolve("OEBPS/c1.xhtml", "../../../../etc/passwd"),
            Some(("etc/passwd".into(), None))
        );
        assert_eq!(
            url_for("a b/c#d.xhtml").unwrap().as_str(),
            "book://book/a%20b/c%23d.xhtml"
        );
        assert_eq!(
            path_of(&url_for("a b/c#d.xhtml").unwrap()).unwrap(),
            "a b/c#d.xhtml"
        );
    }
}
