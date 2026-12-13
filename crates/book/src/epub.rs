//! EPUB 2 and 3 (`epub.js` of foliate-js, what 0.8.1 read): the container
//! names the package; the package gives the metadata, the manifest and the
//! spine; the contents come from the EPUB 3 nav document or the EPUB 2 NCX.
//! Fonts obfuscated by the IDPF or Adobe algorithm are noted for the gate.

use std::collections::HashMap;
use std::fs::File;
use std::sync::{Arc, Mutex};

use roxmltree::Node;
use sha1::Digest;

use crate::book::{
    Book, Format, Info, Markup, Obfuscated, OpenError, Section, Store, TocItem, percent_decode,
    resolve,
};
use crate::xml;

const OPS: &str = "http://www.idpf.org/2007/ops";

fn damaged(what: &str) -> OpenError {
    OpenError::Damaged(format!("This book is damaged: {what}."))
}

fn local<'a>(n: &Node<'a, '_>) -> &'a str {
    n.tag_name().name()
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && local(c) == name)
}

fn children<'a, 'i>(n: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children()
        .filter(move |c| c.is_element() && local(c) == name)
}

fn read_text(store: &Store, path: &str) -> Option<String> {
    store.read(path).map(|b| xml::decode(&b))
}

struct Item {
    id: String,
    path: String,
    media: String,
    properties: String,
}

pub fn open(file: File) -> Result<Book, OpenError> {
    let zip = zip::ZipArchive::new(file)
        .map_err(|_| OpenError::Damaged("This file is not an EPUB book.".into()))?;
    let store = Store::Zip(Mutex::new(zip));
    let container = read_text(&store, "META-INF/container.xml")
        .ok_or_else(|| OpenError::Damaged("This file is not an EPUB book.".into()))?;
    let container = xml::entities_as_numbers(&container).into_owned();
    let cdoc = xml::parse(&container).map_err(|_| damaged("its container cannot be read"))?;
    let opf_path = cdoc
        .descendants()
        .filter(|n| n.is_element() && local(n) == "rootfile")
        .find(|n| {
            n.attribute("media-type")
                .is_none_or(|m| m == "application/oebps-package+xml")
        })
        .and_then(|n| n.attribute("full-path"))
        .map(percent_decode)
        .ok_or_else(|| damaged("it names no package"))?;
    let opf = read_text(&store, &opf_path).ok_or_else(|| damaged("its package is missing"))?;
    let opf = xml::entities_as_numbers(&opf).into_owned();
    let odoc = xml::parse(&opf).map_err(|_| damaged("its package cannot be read"))?;
    let package = odoc.root_element();

    // metadata
    let meta = child(package, "metadata");
    let dc = |name: &str| -> Vec<String> {
        meta.map(|m| {
            m.descendants()
                .filter(|n| n.is_element() && local(n) == name)
                .map(xml::text_of)
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
    };
    let title = dc("title").into_iter().next();
    let authors = dc("creator");
    let author = (!authors.is_empty()).then(|| authors.join(", "));
    let language = dc("language").into_iter().next();
    let identifier = unique_identifier(package);

    // manifest
    let items: Vec<Item> = child(package, "manifest")
        .map(|m| {
            children(m, "item")
                .filter_map(|n| {
                    let href = n.attribute("href")?;
                    let (path, _) = resolve(&opf_path, href)?;
                    Some(Item {
                        id: n.attribute("id").unwrap_or_default().to_string(),
                        path,
                        media: n.attribute("media-type").unwrap_or_default().to_string(),
                        properties: n.attribute("properties").unwrap_or_default().to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let by_id: HashMap<&str, &Item> = items.iter().map(|i| (i.id.as_str(), i)).collect();

    // spine
    let spine = child(package, "spine").ok_or_else(|| damaged("it has no reading order"))?;
    let spine_step = package
        .children()
        .filter(|c| c.is_element())
        .position(|c| c == spine)
        .map_or(6, |i| 2 * (i as u32 + 1));
    let rtl = spine.attribute("page-progression-direction") == Some("rtl");
    let mut sections = Vec::new();
    for r in children(spine, "itemref") {
        let Some(item) = r.attribute("idref").and_then(|id| by_id.get(id)) else {
            continue;
        };
        let markup = if item.media.contains("xhtml") || item.media.contains("xml") {
            Markup::Xhtml
        } else if item.media.contains("html") {
            Markup::Html
        } else {
            // a picture or a PDF in the spine: not a section we can lay out
            continue;
        };
        let linear = r.attribute("linear") != Some("no");
        let size = if linear {
            store.size(&item.path).unwrap_or(0)
        } else {
            0
        };
        sections.push(Section {
            path: item.path.clone(),
            markup,
            size,
            linear,
            itemref_id: r.attribute("id").map(str::to_string),
        });
    }
    if sections.is_empty() {
        return Err(damaged("it has nothing to read"));
    }

    // contents: the EPUB 3 nav, else the NCX
    let mut info = Info {
        format: Format::Epub,
        title,
        author,
        language,
        rtl,
        sections,
        toc: Vec::new(),
        spine_step,
        ids: HashMap::new(),
    };
    let nav = items
        .iter()
        .find(|i| i.properties.split_whitespace().any(|p| p == "nav"));
    let ncx = spine
        .attribute("toc")
        .and_then(|id| by_id.get(id).copied())
        .or_else(|| items.iter().find(|i| i.media == "application/x-dtbncx+xml"));
    let mut toc = nav
        .and_then(|n| read_text(&store, &n.path).map(|t| (n.path.clone(), t)))
        .map(|(p, t)| nav_toc(&info, &p, &t))
        .unwrap_or_default();
    if toc.is_empty() {
        toc = ncx
            .and_then(|n| read_text(&store, &n.path).map(|t| (n.path.clone(), t)))
            .map(|(p, t)| ncx_toc(&info, &p, &t))
            .unwrap_or_default();
    }
    info.toc = toc;

    let fonts = obfuscated_fonts(&store, identifier.as_deref());
    Ok(Book {
        info,
        store: Arc::new(store),
        fonts,
    })
}

/// The identifier `unique-identifier` points at.
fn unique_identifier(package: Node<'_, '_>) -> Option<String> {
    let id = package.attribute("unique-identifier");
    let meta = child(package, "metadata")?;
    let ids: Vec<Node> = meta
        .descendants()
        .filter(|n| n.is_element() && local(n) == "identifier")
        .collect();
    ids.iter()
        .find(|n| id.is_some() && n.attribute("id") == id)
        .or(ids.first())
        .map(|n| n.text().unwrap_or_default().trim().to_string())
}

fn target(info: &Info, base: &str, href: Option<&str>) -> Option<(usize, Option<String>)> {
    let (path, frag) = resolve(base, href?)?;
    Some((info.section_of(&path)?, frag))
}

/// `<nav epub:type="toc">` (or the first `<nav>`): its `ol > li` tree.
fn nav_toc(info: &Info, base: &str, text: &str) -> Vec<TocItem> {
    let text = xml::entities_as_numbers(text);
    let Ok(doc) = xml::parse(&text) else {
        return Vec::new();
    };
    let navs: Vec<Node> = doc
        .descendants()
        .filter(|n| n.is_element() && local(n) == "nav")
        .collect();
    let toc = navs
        .iter()
        .find(|n| {
            n.attribute((OPS, "type"))
                .or_else(|| n.attribute("type"))
                .is_some_and(|t| t.split_whitespace().any(|w| w == "toc"))
        })
        .or(navs.first());
    let Some(ol) = toc.and_then(|n| n.descendants().find(|c| c.is_element() && local(c) == "ol"))
    else {
        return Vec::new();
    };
    nav_list(info, base, ol)
}

fn nav_list(info: &Info, base: &str, ol: Node<'_, '_>) -> Vec<TocItem> {
    children(ol, "li")
        .map(|li| {
            let head = li
                .children()
                .find(|c| c.is_element() && matches!(local(c), "a" | "span"));
            let label = head.map(xml::text_of).unwrap_or_default();
            let href = head
                .filter(|h| local(h) == "a")
                .and_then(|a| a.attribute("href"));
            TocItem {
                label,
                target: target(info, base, href),
                children: child(li, "ol")
                    .map(|o| nav_list(info, base, o))
                    .unwrap_or_default(),
            }
        })
        .collect()
}

/// The NCX's `navMap > navPoint` tree.
fn ncx_toc(info: &Info, base: &str, text: &str) -> Vec<TocItem> {
    let text = xml::entities_as_numbers(text);
    let Ok(doc) = xml::parse(&text) else {
        return Vec::new();
    };
    let Some(map) = doc
        .descendants()
        .find(|n| n.is_element() && local(n) == "navMap")
    else {
        return Vec::new();
    };
    fn points(info: &Info, base: &str, n: Node<'_, '_>) -> Vec<TocItem> {
        children(n, "navPoint")
            .map(|p| TocItem {
                label: child(p, "navLabel").map(xml::text_of).unwrap_or_default(),
                target: target(
                    info,
                    base,
                    child(p, "content").and_then(|c| c.attribute("src")),
                ),
                children: points(info, base, p),
            })
            .collect()
    }
    points(info, base, map)
}

/// `META-INF/encryption.xml`: fonts obfuscated with the IDPF algorithm (key =
/// SHA-1 of the identifier, 1040 bytes) or Adobe's (key = the UUID's bytes, 1024).
fn obfuscated_fonts(store: &Store, identifier: Option<&str>) -> HashMap<String, Obfuscated> {
    let mut out = HashMap::new();
    let (Some(text), Some(id)) = (read_text(store, "META-INF/encryption.xml"), identifier) else {
        return out;
    };
    let text = xml::entities_as_numbers(&text);
    let Ok(doc) = xml::parse(&text) else {
        return out;
    };
    let idpf_key = {
        let clean: String = id.chars().filter(|c| !c.is_whitespace()).collect();
        sha1::Sha1::digest(clean.as_bytes()).to_vec()
    };
    let adobe_key: Option<Vec<u8>> = {
        let hex: String = id
            .trim_start_matches("urn:uuid:")
            .chars()
            .filter(char::is_ascii_hexdigit)
            .collect();
        (hex.len() == 32).then(|| {
            (0..16)
                .filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
                .collect()
        })
    };
    for data in doc
        .descendants()
        .filter(|n| n.is_element() && local(n) == "EncryptedData")
    {
        let algorithm = data
            .descendants()
            .find(|n| n.is_element() && local(n) == "EncryptionMethod")
            .and_then(|n| n.attribute("Algorithm"))
            .unwrap_or_default();
        let Some(uri) = data
            .descendants()
            .find(|n| n.is_element() && local(n) == "CipherReference")
            .and_then(|n| n.attribute("URI"))
        else {
            continue;
        };
        let (path, _) = match resolve("META-INF/x", &format!("../{uri}")) {
            Some(p) => p,
            None => continue,
        };
        let o = match algorithm {
            "http://www.idpf.org/2008/embedding" => Obfuscated {
                key: idpf_key.clone(),
                length: 1040,
            },
            "http://ns.adobe.com/pdf/enc#RC" => match &adobe_key {
                Some(k) => Obfuscated {
                    key: k.clone(),
                    length: 1024,
                },
                None => continue,
            },
            _ => continue,
        };
        out.insert(path, o);
    }
    out
}

/// Undo a font's obfuscation in place.
pub fn deobfuscate(bytes: &mut [u8], o: &Obfuscated) {
    if o.key.is_empty() {
        return;
    }
    let n = bytes.len().min(o.length);
    for (i, b) in bytes[..n].iter_mut().enumerate() {
        *b ^= o.key[i % o.key.len()];
    }
}
