//! The only way out of a document. Blitz has no network of its own (no
//! `blitz-net`): every request a document makes — a stylesheet, an `@import`,
//! a picture, a font — comes here, and what the gate does not answer does not
//! exist.
//!
//! - `data:` is answered;
//! - one scheme of the caller's may be answered by its [`Source`] (a book's
//!   `book://book/<path>` from the book's own files);
//! - everything else — `http(s):`, `file:`, `ftp:`, … — is refused and written
//!   down ([`Gate::refused`]). The gate never fetches: it cannot reach the
//!   network, or any file the source does not hand it, even by mistake.
//!
//! What it answers is looked at once more: markup (an SVG picture, plain or
//! gzipped, from the book or a `data:` URL) nested deeper than
//! [`crate::doc::MAX_DEPTH`] is refused — Blitz hands SVG to usvg, which recurses
//! down the tree, and 20 000 nested `<g>`s overflowed its stack.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};

/// What a source says about a URL of its scheme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Bytes(Vec<u8>),
    /// Asked for something the source has not got (not refused: just missing).
    Missing,
    /// A URL of its scheme it will not answer (written down as refused).
    Refused,
}

/// The caller's own scheme: `(scheme, answer)`.
pub type Source = Box<dyn Fn(&url::Url) -> Answer + Send + Sync>;

#[derive(Default)]
pub struct Gate {
    source: Option<(String, Source)>,
    refused: Mutex<Vec<String>>,
    answered: AtomicUsize,
}

impl std::fmt::Debug for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.source {
            Some((scheme, _)) => write!(f, "Gate(data:, {scheme}:)"),
            None => f.write_str("Gate(data:)"),
        }
    }
}

impl Gate {
    /// A gate that answers `data:` and nothing else.
    pub fn new() -> Gate {
        Gate::default()
    }

    /// A gate that also answers `scheme:` URLs from `source`.
    pub fn with_source(scheme: &str, source: Source) -> Gate {
        Gate {
            source: Some((scheme.to_string(), source)),
            ..Gate::default()
        }
    }

    /// What was refused so far (the URLs, in order).
    pub fn refused(&self) -> Vec<String> {
        self.refused.lock().map(|r| r.clone()).unwrap_or_default()
    }

    /// How many requests were answered (from `data:` or the source) so far.
    pub fn answered(&self) -> usize {
        self.answered.load(Ordering::Relaxed)
    }

    /// The bytes for `url`, or `None` (refused or missing).
    pub fn answer(&self, url: &url::Url) -> Option<Vec<u8>> {
        let got = match (url.scheme(), &self.source) {
            ("data", _) => data_url::DataUrl::process(url.as_str())
                .ok()
                .and_then(|d| d.decode_to_vec().ok())
                .map(|(b, _)| b),
            (scheme, Some((own, source))) if scheme == own => match source(url) {
                Answer::Bytes(b) => Some(b),
                Answer::Missing => None,
                Answer::Refused => {
                    self.refuse(url);
                    return None;
                }
            },
            _ => {
                self.refuse(url);
                return None;
            }
        };
        let got = match got {
            Some(b) if !markup_ok(&b) => {
                self.refuse(url);
                None
            }
            other => other,
        };
        if got.is_some() {
            self.answered.fetch_add(1, Ordering::Relaxed);
        }
        got
    }

    fn refuse(&self, url: &url::Url) {
        if let Ok(mut r) = self.refused.lock() {
            r.push(url.to_string());
        }
    }
}

/// The most a gzipped answer is unpacked to for the look at its markup.
const UNPACK_LIMIT: u64 = 64 * 1024 * 1024;

/// Whether an answer may go to Blitz: anything that is not markup, or markup
/// (plain or gzipped) within the depth limit.
fn markup_ok(bytes: &[u8]) -> bool {
    use std::io::Read;
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        let read = flate2::read::GzDecoder::new(bytes)
            .take(UNPACK_LIMIT + 1)
            .read_to_end(&mut out);
        return read.is_ok() && out.len() as u64 <= UNPACK_LIMIT && markup_ok(&out);
    }
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace() && !matches!(*b, 0xEF | 0xBB | 0xBF))
        .unwrap_or(bytes.len());
    if bytes.get(start) != Some(&b'<') {
        return true;
    }
    let text = String::from_utf8_lossy(bytes);
    crate::doc::markup_depth(&text, crate::doc::Markup::Xhtml, crate::doc::MAX_DEPTH)
        <= crate::doc::MAX_DEPTH
}

impl NetProvider for Gate {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url.to_string();
        match self.answer(&request.url) {
            Some(bytes) => handler.bytes(url, Bytes::from(bytes)),
            None => handler.error(url, "refused".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_and_the_own_scheme_are_answered_the_rest_refused() {
        let gate = Gate::with_source(
            "book",
            Box::new(|u: &url::Url| match (u.host_str(), u.path()) {
                (Some("book"), "/a.css") => Answer::Bytes(b"p{}".to_vec()),
                (Some("book"), _) => Answer::Missing,
                _ => Answer::Refused,
            }),
        );
        let ask = |s: &str| gate.answer(&url::Url::parse(s).expect("a URL"));
        assert_eq!(ask("book://book/a.css"), Some(b"p{}".to_vec()));
        assert_eq!(ask("book://book/missing.css"), None);
        assert_eq!(ask("data:text/plain,hi"), Some(b"hi".to_vec()));
        for u in [
            "book://elsewhere/a.css",
            "file:///etc/hostname",
            "https://example.org/a.png",
            "about:blank",
        ] {
            assert_eq!(ask(u), None, "{u}");
        }
        assert_eq!(gate.refused().len(), 4);
        assert_eq!(gate.answered(), 2);
        // a plain gate refuses another scheme's URLs too
        let plain = Gate::new();
        assert_eq!(
            plain.answer(&url::Url::parse("book://book/a.css").expect("a URL")),
            None
        );
        assert_eq!(plain.refused(), vec!["book://book/a.css".to_string()]);
    }

    #[test]
    fn markup_nested_too_deeply_is_refused() {
        // an SVG of 20 000 nested <g>s (a few KB in a book's zip) would overflow
        // usvg's recursion inside Blitz
        let deep = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\">{}{}</svg>",
            "<g>".repeat(20_000),
            "</g>".repeat(20_000)
        );
        let svg = deep.clone();
        let gate = Gate::with_source(
            "book",
            Box::new(move |u: &url::Url| match u.path() {
                "/deep.svg" => Answer::Bytes(svg.clone().into_bytes()),
                "/deep.svgz" => {
                    use std::io::Write;
                    let mut gz =
                        flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
                    gz.write_all(svg.as_bytes()).unwrap();
                    Answer::Bytes(gz.finish().unwrap())
                }
                _ => {
                    Answer::Bytes(b"<svg xmlns=\"http://www.w3.org/2000/svg\"><g/></svg>".to_vec())
                }
            }),
        );
        let ask = |s: &str| gate.answer(&url::Url::parse(s).expect("a URL"));
        assert_eq!(ask("book://book/deep.svg"), None);
        assert_eq!(ask("book://book/deep.svgz"), None);
        assert!(ask("book://book/fine.svg").is_some());
        // a data: URL is looked at the same way
        let data = format!(
            "data:image/svg+xml,{}",
            deep.replace('<', "%3C").replace('>', "%3E")
        );
        assert_eq!(ask(&data), None);
        // not markup: answered as it is
        assert!(ask("data:text/css,p{color:red}").is_some());
        assert_eq!(gate.refused().len(), 3);
    }
}
