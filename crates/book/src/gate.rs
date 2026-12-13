//! The only way out of a book. Blitz has no network of its own: every request
//! a section makes — a stylesheet, an `@import`, a picture, a font — comes
//! here, and what the gate does not answer does not exist.
//!
//! - `book://book/<path>` is answered from the book itself (its zip, or the
//!   FB2 turned into XHTML), obfuscated fonts un-obfuscated;
//! - `data:` is answered;
//! - everything else — `http(s):`, `file:`, `ftp:`, … — is refused and
//!   written down ([`Gate::refused`]). The gate never fetches: it cannot
//!   reach the network, or any file outside the book, even by mistake.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};

use crate::book::{Obfuscated, Store, path_of};

pub struct Gate {
    store: Arc<Store>,
    fonts: Arc<HashMap<String, Obfuscated>>,
    refused: Mutex<Vec<String>>,
    answered: Mutex<usize>,
}

impl Gate {
    pub fn new(store: Arc<Store>, fonts: Arc<HashMap<String, Obfuscated>>) -> Gate {
        Gate {
            store,
            fonts,
            refused: Mutex::new(Vec::new()),
            answered: Mutex::new(0),
        }
    }

    /// What was refused so far (the URLs, in order).
    pub fn refused(&self) -> Vec<String> {
        self.refused.lock().map(|r| r.clone()).unwrap_or_default()
    }

    /// How many requests were answered from the book or `data:`.
    pub fn answered(&self) -> usize {
        self.answered.lock().map(|a| *a).unwrap_or(0)
    }

    /// The bytes for `url`, or `None` (refused or not in the book).
    pub fn answer(&self, url: &url::Url) -> Option<Vec<u8>> {
        let got = match url.scheme() {
            "data" => data_url::DataUrl::process(url.as_str())
                .ok()
                .and_then(|d| d.decode_to_vec().ok())
                .map(|(b, _)| b),
            "book" => match path_of(url) {
                Some(path) => self.store.read(&path).map(|mut b| {
                    if let Some(o) = self.fonts.get(&path) {
                        crate::epub::deobfuscate(&mut b, o);
                    }
                    b
                }),
                None => {
                    self.refuse(url);
                    return None;
                }
            },
            _ => {
                self.refuse(url);
                return None;
            }
        };
        if got.is_some()
            && let Ok(mut a) = self.answered.lock()
        {
            *a += 1;
        }
        got
    }

    fn refuse(&self, url: &url::Url) {
        if let Ok(mut r) = self.refused.lock() {
            r.push(url.to_string());
        }
    }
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
