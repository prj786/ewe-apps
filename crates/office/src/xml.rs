//! Reading big XML parts in bounded memory: a worksheet with a million rows or an
//! ODS `content.xml` of 200 MB is read in chunks and only the first rows of
//! each table are kept (the viewer shows the first 5000). The scanner knows
//! tags, comments, CDATA and processing instructions — enough to skip a
//! subtree and to close what is open when it stops early — and hands the kept
//! text to `roxmltree`.

use std::io::Read;

/// Elements named `local` (any prefix) beyond the first `keep` under one
/// parent are left out; `stop` = stop reading at the first one left out (a
/// worksheet has nothing after its rows that the viewer needs).
pub fn read_filtered(
    mut r: impl Read,
    local: &str,
    keep: usize,
    stop: bool,
    limit: u64,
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
            // the end of this markup
            let rest = &buf[lt..];
            let end = if rest.starts_with(b"<!--") {
                find(buf, b"-->", lt + 4).map(|e| e + 3)
            } else if rest.starts_with(b"<![CDATA[") {
                find(buf, b"]]>", lt + 9).map(|e| e + 3)
            } else if rest.starts_with(b"<?") {
                find(buf, b"?>", lt + 2).map(|e| e + 2)
            } else {
                let mut q: Option<u8> = None;
                let mut e = None;
                for (k, b) in rest.iter().enumerate().skip(1) {
                    match (q, *b) {
                        (Some(c), b) if b == c => q = None,
                        (Some(_), _) => {}
                        (None, b'"' | b'\'') => q = Some(*b),
                        (None, b'>') => {
                            e = Some(lt + k + 1);
                            break;
                        }
                        _ => {}
                    }
                }
                e
            };
            let Some(end) = end else {
                if eof {
                    if self.skipping.is_none() {
                        out.extend_from_slice(&buf[lt..]);
                    }
                    return buf.len();
                }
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
                self.stack.pop();
                self.counts.pop();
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
                    let c = self.counts.last_mut().expect("the root count");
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
