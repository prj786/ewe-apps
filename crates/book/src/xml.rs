//! The XML a book is made of, made readable: bytes in any encoding a book
//! declares (FB2 is often windows-1251), and HTML's named entities (`&nbsp;`,
//! `&mdash;`) — which XHTML chapters and nav documents use without the DTD
//! that names them — written as numbers so a strict XML parser takes them.

/// The text of `bytes`: a BOM wins, then the encoding the XML declaration
/// names, then UTF-8 (lossy).
pub fn decode(bytes: &[u8]) -> String {
    if let Some((enc, bom)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc
            .decode_without_bom_handling(&bytes[bom..])
            .0
            .into_owned();
    }
    if let Some(enc) = declared(bytes).and_then(|l| encoding_rs::Encoding::for_label(l.as_bytes()))
        && enc != encoding_rs::UTF_8
    {
        return enc.decode_without_bom_handling(bytes).0.into_owned();
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// `encoding="…"` of the XML declaration, if there is one.
fn declared(bytes: &[u8]) -> Option<String> {
    let head = &bytes[..bytes.len().min(200)];
    let head = String::from_utf8_lossy(head);
    let decl = head.strip_prefix("<?xml")?;
    let decl = &decl[..decl.find("?>")?];
    let at = decl.find("encoding")?;
    let rest = decl[at + "encoding".len()..]
        .trim_start()
        .strip_prefix('=')?;
    let rest = rest.trim_start();
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &rest[1..];
    Some(rest[..rest.find(quote)?].to_string())
}

/// Named entities other than XML's five become numeric references; an
/// unknown name is left as it is (the parser then says what is wrong).
pub fn entities_as_numbers(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('&') {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest[1..]
            .find(|c: char| !c.is_ascii_alphanumeric())
            .map(|i| i + 1);
        match end {
            Some(end) if end > 1 && rest[end..].starts_with(';') => {
                let name = &rest[1..end];
                let whole = &rest[..=end];
                if matches!(name, "lt" | "gt" | "amp" | "quot" | "apos") {
                    out.push_str(whole);
                } else {
                    let decoded = html_escape::decode_html_entities(whole);
                    if decoded == whole {
                        out.push_str(whole);
                    } else {
                        for c in decoded.chars() {
                            out.push_str(&format!("&#{};", c as u32));
                        }
                    }
                }
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.into()
}

/// Elements nested deeper than this are refused: a crafted file (800 nested
/// `<div>`s, 10 000 nested `<w:sdt>`s) would recurse a converter — or Blitz
/// after it — off its thread's stack, and that kills the whole app.
pub const MAX_DEPTH: usize = 512;

/// How deep `doc`'s nodes nest (one pass in document order, each node one
/// deeper than its parent; never recursed).
pub fn depth(doc: &roxmltree::Document<'_>) -> usize {
    let mut depths: Vec<u32> = Vec::new();
    let mut max = 0;
    for n in doc.descendants() {
        let d = n
            .parent()
            .and_then(|p| depths.get(p.id().get_usize()))
            .map_or(0, |d| d + 1);
        let i = n.id().get_usize();
        if depths.len() <= i {
            depths.resize(i + 1, 0);
        }
        depths[i] = d;
        max = max.max(d);
    }
    max as usize
}

/// Parse `text` as XML, tolerating a DOCTYPE and HTML's named entities;
/// deeper than [`MAX_DEPTH`] is refused.
pub fn parse(text: &str) -> Result<roxmltree::Document<'_>, String> {
    let doc = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..roxmltree::ParsingOptions::default()
        },
    )
    .map_err(|e| e.to_string())?;
    if depth(&doc) > MAX_DEPTH {
        return Err("it is nested too deeply to show".into());
    }
    Ok(doc)
}

/// Collapse white space as `normalizeWhitespace` does (foliate).
pub fn squash(s: &str) -> String {
    s.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text of an element and its descendants, squashed.
pub fn text_of(node: roxmltree::Node<'_, '_>) -> String {
    let mut s = String::new();
    for d in node.descendants() {
        if d.is_text()
            && let Some(t) = d.text()
        {
            s.push_str(t);
        }
    }
    squash(&s)
}

/// Text for an XML/XHTML document: `&`, `<`, `>` escaped.
pub fn escape_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

/// An attribute value, double-quoted.
pub fn escape_attr(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_entities_become_numbers_and_xmls_own_stay() {
        assert_eq!(
            entities_as_numbers("a&nbsp;b &amp; c&mdash;&lt;&#160;&bogus; & x"),
            "a&#160;b &amp; c&#8212;&lt;&#160;&bogus; & x"
        );
        assert!(parse(&entities_as_numbers("<p>a&nbsp;b&hellip;</p>")).is_ok());
    }

    #[test]
    fn the_declared_encoding_is_read() {
        let (bytes, _, _) = encoding_rs::WINDOWS_1251
            .encode("<?xml version=\"1.0\" encoding=\"windows-1251\"?><p>Овца</p>");
        assert!(decode(&bytes).contains("Овца"));
        assert_eq!(decode(b"\xef\xbb\xbf<p>x</p>"), "<p>x</p>");
        assert_eq!(squash("  a \n\t b "), "a b");
    }
}
