//! Reading big XML parts in bounded memory: a worksheet with a million rows or an
//! ODS `content.xml` of 200 MB is read in chunks and only the first rows of
//! each table are kept (the viewer shows the first 5000). The scanner knows
//! tags, comments, CDATA and processing instructions — enough to skip a
//! subtree and to close what is open when it stops early — and hands the kept
//! text to `roxmltree`.
//!
//! Crafted parts cost little: markup cut by a chunk's end is scanned on from
//! where the last chunk left it (never again from its start: an unterminated
//! `<!--` of 64 MB was quadratic), a stray end tag never takes the root's
//! count away, and what is kept stops at [`KEEP_LIMIT`] bytes.

use std::io::Read;

/// The most text kept for the parser (a row of two million cells is not kept whole).
pub const KEEP_LIMIT: usize = 32 * 1024 * 1024;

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

/// Parse `text`, refusing elements nested deeper than [`MAX_DEPTH`].
pub fn parse(text: &str) -> Result<roxmltree::Document<'_>, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    if depth(&doc) > MAX_DEPTH {
        return Err("it is nested too deeply to show".into());
    }
    Ok(doc)
}

/// Elements named `local` (any prefix) beyond the first `keep` under one
/// parent are left out; `stop` = stop reading at the first one left out (a
/// worksheet has nothing after its rows that the viewer needs).
pub fn read_filtered(
    r: impl Read,
    local: &str,
    keep: usize,
    stop: bool,
    limit: u64,
) -> std::io::Result<String> {
    read_filtered_to(r, local, keep, stop, limit, KEEP_LIMIT)
}

/// [`read_filtered`] keeping at most `keep_limit` bytes.
fn read_filtered_to(
    mut r: impl Read,
    local: &str,
    keep: usize,
    stop: bool,
    limit: u64,
    keep_limit: usize,
) -> std::io::Result<String> {
    let mut buf: Vec<u8> = Vec::new();
    let mut out: Vec<u8> = Vec::new();
    let mut f = Filter::new(local.as_bytes(), keep, stop);
    let mut chunk = vec![0u8; 256 * 1024];
    let mut read_total = 0u64;
    loop {
        let n = r.read(&mut chunk)?;
        read_total += n as u64;
        if n > 0 {
            buf.extend_from_slice(&chunk[..n]);
        }
        let eof = n == 0 || read_total > limit;
        let used = f.run(&buf, &mut out, eof);
        buf.drain(..used);
        if out.len() > keep_limit {
            f.stopped = true;
        }
        if f.stopped || eof {
            break;
        }
    }
    // close whatever is still open
    for name in f.stack.iter().rev() {
        out.extend_from_slice(b"</");
        out.extend_from_slice(name);
        out.push(b'>');
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

struct Filter<'a> {
    local: &'a [u8],
    keep: usize,
    /// Open elements (qualified names) and, per open element, how many
    /// `local` children it has had.
    stack: Vec<Vec<u8>>,
    counts: Vec<usize>,
    /// Inside a left-out subtree: its depth in `stack` terms.
    skipping: Option<usize>,
    skipped: bool,
    stop: bool,
    stopped: bool,
    /// Markup cut by the last chunk's end (it starts the next buffer): how far
    /// into it the scan already got, and the quote a tag's scan was inside.
    resume: Option<(usize, Option<u8>)>,
}

fn local_of(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|b| *b == b':') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= hay.len() {
        return None;
    }
    hay[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

impl<'a> Filter<'a> {
    fn new(local: &'a [u8], keep: usize, stop: bool) -> Self {
        Filter {
            local,
            keep,
            stack: Vec::new(),
            counts: vec![0],
            skipping: None,
            skipped: false,
            stop,
            stopped: false,
            resume: None,
        }
    }

    /// Scan `buf`, copying what is kept into `out`; returns how many bytes were
    /// used (a tag cut by the chunk's end waits for the next chunk).
    fn run(&mut self, buf: &[u8], out: &mut Vec<u8>, eof: bool) -> usize {
        let mut i = 0;
        while i < buf.len() {
            let Some(lt) = buf[i..].iter().position(|b| *b == b'<').map(|p| p + i) else {
                if self.skipping.is_none() {
                    out.extend_from_slice(&buf[i..]);
                }
                return buf.len();
            };
            if self.skipping.is_none() {
                out.extend_from_slice(&buf[i..lt]);
            }
            // the end of this markup, scanned on from where a cut chunk left it
            let rest = &buf[lt..];
            let (from, quote) = match self.resume.take() {
                Some((at, q)) if lt == 0 => (at, q),
                _ => (0, None),
            };
            let closer: Option<(&[u8], usize)> = if rest.starts_with(b"<!--") {
                Some((b"-->", 4))
            } else if rest.starts_with(b"<![CDATA[") {
                Some((b"]]>", 9))
            } else if rest.starts_with(b"<?") {
                Some((b"?>", 2))
            } else {
                None
            };
            let (end, cut_at, cut_quote) = match closer {
                Some((needle, open)) => {
                    let start = lt + open.max(from);
                    match find(buf, needle, start) {
                        Some(e) => (Some(e + needle.len()), 0, None),
                        // next time: from where a needle cut in half could begin
                        None => (
                            None,
                            (buf.len() - lt).saturating_sub(needle.len() - 1).max(open),
                            None,
                        ),
                    }
                }
                None => {
                    let mut q = quote;
                    let mut e = None;
                    let mut k = from.max(1);
                    while k < rest.len() {
                        let b = rest[k];
                        match (q, b) {
                            (Some(c), b) if b == c => q = None,
                            (Some(_), _) => {}
                            (None, b'"' | b'\'') => q = Some(b),
                            (None, b'>') => {
                                e = Some(lt + k + 1);
                                break;
                            }
                            _ => {}
                        }
                        k += 1;
                    }
                    (e, rest.len(), q)
                }
            };
            let Some(end) = end else {
                if eof {
                    if self.skipping.is_none() {
                        out.extend_from_slice(&buf[lt..]);
                    }
                    return buf.len();
                }
                self.resume = Some((cut_at, cut_quote));
                return lt;
            };
            let tag = &buf[lt..end];
            let kind = tag.get(1).copied().unwrap_or(b'!');
            if kind == b'!' || kind == b'?' {
                if self.skipping.is_none() {
                    out.extend_from_slice(tag);
                }
            } else if kind == b'/' {
                let depth = self.stack.len();
                // a stray end tag (nothing open) closes nothing: the root's
                // count stays
                if self.stack.pop().is_some() {
                    self.counts.pop();
                }
                match self.skipping {
                    Some(d) if d == depth => self.skipping = None,
                    Some(_) => {}
                    None => out.extend_from_slice(tag),
                }
            } else {
                let name_end = tag[1..]
                    .iter()
                    .position(|b| b.is_ascii_whitespace() || *b == b'>' || *b == b'/')
                    .map_or(tag.len(), |p| p + 1);
                let name = tag[1..name_end].to_vec();
                let empty = tag.ends_with(b"/>");
                let mut leave_out = self.skipping.is_some();
                if self.skipping.is_none() && local_of(&name) == self.local {
                    if self.counts.is_empty() {
                        self.counts.push(0);
                    }
                    let Some(c) = self.counts.last_mut() else {
                        return buf.len();
                    };
                    *c += 1;
                    if *c > self.keep {
                        leave_out = true;
                        self.skipped = true;
                        if self.stop {
                            // a reader that stops here has what it needs
                            self.stopped = true;
                            return end;
                        }
                    }
                }
                if !leave_out {
                    out.extend_from_slice(tag);
                }
                if !empty {
                    self.stack.push(name);
                    self.counts.push(0);
                    if leave_out && self.skipping.is_none() {
                        self.skipping = Some(self.stack.len());
                    }
                }
            }
            i = end;
        }
        buf.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_first_rows_and_closes_what_is_open() {
        let xml = r#"<?xml version="1.0"?><x:ws xmlns:x="u"><x:data><x:row r="1"><c>1</c></x:row><x:row r="2"><c>2</c></x:row><x:row r="3"/><x:row r="4"><c>4</c></x:row></x:data><tail/></x:ws>"#;
        let kept = read_filtered(xml.as_bytes(), "row", 2, true, u64::MAX).unwrap();
        let doc = roxmltree::Document::parse(&kept).unwrap();
        let rows: Vec<_> = doc
            .descendants()
            .filter(|n| n.tag_name().name() == "row")
            .collect();
        assert_eq!(rows.len(), 2);
        assert!(kept.ends_with("</x:data></x:ws>"), "{kept}");
    }

    #[test]
    fn stray_end_tags_do_not_take_the_roots_count() {
        // the review's 1.1 KB workbook: `</a></b>` before anything was open
        // panicked ("the root count") and aborted the app
        for xml in [
            r#"<?xml version="1.0"?></a></b><worksheet><sheetData><row r="1"><c><v>x</v></c></row></sheetData></worksheet>"#,
            r#"<?xml version="1.0"?></a><row r="1"><c><v>x</v></c></row><worksheet><sheetData><row r="2"/></sheetData></worksheet>"#,
        ] {
            let kept = read_filtered(xml.as_bytes(), "row", 5, true, u64::MAX).unwrap();
            assert!(kept.contains("row"), "{kept}");
        }
    }

    /// A reader that hands out `n` bytes at a time.
    struct Trickle<'a>(&'a [u8], usize);
    impl Read for Trickle<'_> {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            let n = self.1.min(out.len()).min(self.0.len());
            out[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    #[test]
    fn an_unterminated_comment_or_tag_is_scanned_once() {
        // 8 MB of `<!--aaaa…` in 256 KB chunks: each chunk is scanned once, not
        // the whole buffer again (that was quadratic: 64 MB took 190 s)
        let mut xml = b"<worksheet><!--".to_vec();
        xml.resize(8 * 1024 * 1024, b'a');
        let t = std::time::Instant::now();
        let kept = read_filtered(Trickle(&xml, 256 * 1024), "row", 5, true, u64::MAX).unwrap();
        assert!(
            t.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            t.elapsed()
        );
        assert!(kept.starts_with("<worksheet>"));
        // the same for a tag that never ends (inside a quote too)
        let mut tag = b"<worksheet><row a=\"".to_vec();
        tag.resize(8 * 1024 * 1024, b'b');
        let t = std::time::Instant::now();
        let _ = read_filtered(Trickle(&tag, 256 * 1024), "row", 5, true, u64::MAX).unwrap();
        assert!(
            t.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            t.elapsed()
        );
        // a comment cut across chunks still ends where it ends
        let mut x = b"<t><!--".to_vec();
        x.extend(std::iter::repeat_n(b'c', 1000));
        x.extend_from_slice(b"--><row/><row/></t>");
        let kept = read_filtered(Trickle(&x, 7), "row", 1, false, u64::MAX).unwrap();
        let doc = roxmltree::Document::parse(&kept).unwrap();
        assert_eq!(
            doc.descendants()
                .filter(|n| n.tag_name().name() == "row")
                .count(),
            1
        );
    }

    #[test]
    fn what_is_kept_stops_at_the_limit() {
        // one row of very many cells is not kept whole (here a 64 KB limit)
        let mut xml = String::from("<t><row>");
        for _ in 0..20_000 {
            xml.push_str("<c><v>abcdefghij</v></c>");
        }
        xml.push_str("</row></t>");
        let limit = 64 * 1024;
        let kept = read_filtered_to(
            Trickle(xml.as_bytes(), 4096),
            "row",
            5,
            false,
            u64::MAX,
            limit,
        )
        .unwrap();
        assert!(kept.len() < limit + 8192, "{}", kept.len());
        assert!(roxmltree::Document::parse(&kept).is_ok());
    }

    #[test]
    fn a_chunk_boundary_inside_a_tag_waits() {
        let xml = format!(
            "<t>{}</t>",
            (0..20_000)
                .map(|i| format!("<row a=\"x>y\"><v>{i}</v></row>"))
                .collect::<String>()
        );
        let kept = read_filtered(xml.as_bytes(), "row", 15_000, false, u64::MAX).unwrap();
        let doc = roxmltree::Document::parse(&kept).unwrap();
        assert_eq!(
            doc.descendants()
                .filter(|n| n.tag_name().name() == "row")
                .count(),
            15_000
        );
    }
}
