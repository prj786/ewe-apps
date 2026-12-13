//! EPUB CFIs, as far as a reading position needs them: `epubcfi(/6/4[id]!/4/10/1:52)`
//! — the spine item, then element steps (even: the n-th element child × 2),
//! a text step (odd: the text between elements) and a character offset in
//! UTF-16 units. foliate wrote ranges (`parent,start,end`); the start is the
//! place. The port writes the collapsed form, which 0.8.1 reads too: the two
//! apps keep each other's places in `positions.json` until the switch.

/// One step down the tree: its index (even = element, odd = text) and the
/// `[id]` assertion if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub index: u32,
    pub id: Option<String>,
}

/// A parsed reading position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cfi {
    /// The spine item's step (`/6/4` → 4): section = index / 2 - 1.
    pub spine: u32,
    /// The steps inside the section's document, from its root element.
    pub path: Vec<Step>,
    /// A character offset (UTF-16 units) in the last (text) step.
    pub offset: Option<u32>,
}

impl Cfi {
    /// The section this points into.
    pub fn section(&self) -> Option<usize> {
        (self.spine >= 2 && self.spine.is_multiple_of(2)).then(|| self.spine as usize / 2 - 1)
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut esc = false;
    for c in s.chars() {
        if c == '^' && !esc {
            esc = true;
            continue;
        }
        esc = false;
        out.push(c);
    }
    out
}

fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if matches!(c, '^' | '[' | ']' | '(' | ')' | ',' | ';' | '=') {
            out.push('^');
        }
        out.push(c);
    }
    out
}

/// Split at `sep` outside `[...]` assertions and `^` escapes.
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let (mut depth, mut esc) = (0, false);
    for c in s.chars() {
        if esc {
            esc = false;
            if let Some(p) = parts.last_mut() {
                p.push(c);
            }
            continue;
        }
        match c {
            '^' => {
                esc = true;
                if let Some(p) = parts.last_mut() {
                    p.push(c);
                }
                continue;
            }
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        if c == sep && depth == 0 {
            parts.push(String::new());
        } else if let Some(p) = parts.last_mut() {
            p.push(c);
        }
    }
    parts
}

/// `/4/10[x]/1:52` → steps and an offset.
fn steps(s: &str) -> Option<(Vec<Step>, Option<u32>)> {
    let mut out = Vec::new();
    let mut offset = None;
    let mut rest = s.trim();
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('/') {
            let digits = r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len());
            let index: u32 = r[..digits].parse().ok()?;
            rest = &r[digits..];
            let mut id = None;
            if let Some(r) = rest.strip_prefix('[') {
                // up to the unescaped `]`
                let mut end = None;
                let mut esc = false;
                for (i, c) in r.char_indices() {
                    if esc {
                        esc = false;
                        continue;
                    }
                    if c == '^' {
                        esc = true;
                    } else if c == ']' {
                        end = Some(i);
                        break;
                    }
                }
                let end = end?;
                let inner = &r[..end];
                let inner = split_top(inner, ';').into_iter().next().unwrap_or_default();
                id = Some(unescape(&inner)).filter(|s| !s.is_empty());
                rest = &r[end + 1..];
            }
            out.push(Step { index, id });
        } else if let Some(r) = rest.strip_prefix(':') {
            let digits = r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len());
            offset = r[..digits].parse().ok();
            // a text assertion or a side bias may follow: not needed for a place
            break;
        } else if rest.starts_with('~') || rest.starts_with('@') {
            // a temporal or spatial offset: the element is enough
            break;
        } else {
            return None;
        }
    }
    Some((out, offset))
}

/// Parse `epubcfi(…)`; a range gives its start.
pub fn parse(s: &str) -> Option<Cfi> {
    let inner = s.trim().strip_prefix("epubcfi(")?.strip_suffix(')')?;
    let parts = split_top(inner, ',');
    // a range: parent + start
    let whole = match parts.as_slice() {
        [one] => one.clone(),
        [parent, start, ..] => format!("{parent}{start}"),
        _ => return None,
    };
    let mut halves = split_top(&whole, '!').into_iter();
    let (spine_steps, _) = steps(&halves.next()?)?;
    let spine = spine_steps.get(1)?.index;
    let (path, offset) = match halves.next() {
        Some(h) => steps(&h)?,
        None => (Vec::new(), None),
    };
    Some(Cfi {
        spine,
        path,
        offset,
    })
}

/// Write a collapsed CFI.
pub fn write(
    spine_step: u32,
    section: usize,
    itemref_id: Option<&str>,
    cfi: &[Step],
    offset: Option<u32>,
) -> String {
    let mut s = format!("epubcfi(/{spine_step}/{}", 2 * (section + 1));
    if let Some(id) = itemref_id {
        s.push_str(&format!("[{}]", escape(id)));
    }
    s.push('!');
    for st in cfi {
        s.push_str(&format!("/{}", st.index));
        if let Some(id) = &st.id {
            s.push_str(&format!("[{}]", escape(id)));
        }
    }
    if let Some(o) = offset {
        s.push_str(&format!(":{o}"));
    }
    s.push(')');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(index: u32) -> Step {
        Step { index, id: None }
    }

    #[test]
    fn foliates_ranges_and_our_points_read_back() {
        // what 0.8.1 stored (a range over the page in view)
        let c = parse("epubcfi(/6/4!/4/10,/1:52,/3:8)").unwrap();
        assert_eq!(c.section(), Some(1));
        assert_eq!(c.path, vec![st(4), st(10), st(1)]);
        assert_eq!(c.offset, Some(52));
        // with assertions and escapes
        let c = parse("epubcfi(/6/14[chap^[1^]]!/4[body01]/10/2/1:3[xx,y])").unwrap();
        assert_eq!(c.section(), Some(6));
        assert_eq!(c.path[0].id.as_deref(), Some("body01"));
        assert_eq!(c.path.len(), 4);
        assert_eq!(c.offset, Some(3));
        // ours round-trips
        let s = write(6, 2, Some("c3"), &[st(4), st(2), st(1)], Some(120));
        assert_eq!(s, "epubcfi(/6/6[c3]!/4/2/1:120)");
        let c = parse(&s).unwrap();
        assert_eq!((c.section(), c.offset), (Some(2), Some(120)));
        // the start of a section
        assert_eq!(parse("epubcfi(/6/2!/4)").unwrap().section(), Some(0));
        assert_eq!(parse("ewe:2:0.5"), None);
        assert_eq!(parse("epubcfi(/6/3!/4)").unwrap().section(), None);
    }
}
