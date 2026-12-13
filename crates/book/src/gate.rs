//! The only way out of a book: ewe-html's gate ([`ewe_html::Gate`]) with the
//! book as its own scheme. Every request a section makes — a stylesheet, an
//! `@import`, a picture, a font — goes through it:
//!
//! - `book://book/<path>` is answered from the book itself (its zip, or the
//!   FB2 turned into XHTML), obfuscated fonts un-obfuscated; another host is
//!   refused;
//! - `data:` is answered;
//! - everything else — `http(s):`, `file:`, `ftp:`, … — is refused and
//!   written down ([`Gate::refused`]). The gate never fetches: it cannot
//!   reach the network, or any file outside the book, even by mistake.

use std::collections::HashMap;
use std::sync::Arc;

pub use ewe_html::Gate;
use ewe_html::{Answer, gate::Source};

use crate::book::{Obfuscated, Store, path_of};

/// The gate of a book whose files are `store`.
pub fn new(store: Arc<Store>, fonts: Arc<HashMap<String, Obfuscated>>) -> Gate {
    let source: Source = Box::new(move |url: &url::Url| match path_of(url) {
        Some(path) => match store.read(&path) {
            Some(mut b) => {
                if let Some(o) = fonts.get(&path) {
                    crate::epub::deobfuscate(&mut b, o);
                }
                Answer::Bytes(b)
            }
            None => Answer::Missing,
        },
        None => Answer::Refused,
    });
    Gate::with_source("book", source)
}
