//! Subtitle lines on the clock. A sidecar file (`.srt`, `.ass`, `.vtt` … in any
//! encoding) is read by ewe-player-core's `subs::to_vtt` and parsed here into cues; a
//! subtitle stream inside the file arrives as text from GStreamer's appsink with its
//! time. Either way the view shows the cues that cover the playback position, and the
//! app wakes at the next cue's edge — never on a clock of its own.

/// One line (or a few) on screen from `start` to `end`, seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// The whole cue in italics (`<i>…</i>`, an ASS `{\i1}`).
    pub italic: bool,
}

/// `00:01:02.345` / `01:02.345` → seconds.
fn parse_time(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', ".");
    let parts: Vec<&str> = t.split(':').collect();
    let (h, m, s) = match parts.as_slice() {
        [h, m, s] => (
            h.parse::<f64>().ok()?,
            m.parse::<f64>().ok()?,
            s.parse::<f64>().ok()?,
        ),
        [m, s] => (0.0, m.parse::<f64>().ok()?, s.parse::<f64>().ok()?),
        _ => return None,
    };
    Some(h * 3600.0 + m * 60.0 + s)
}

/// The cues of a WebVTT text (what `subs::to_vtt` makes of every sidecar format).
pub fn parse_vtt(vtt: &str) -> Vec<Cue> {
    let text = vtt.replace("\r\n", "\n");
    let mut out = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((a, b)) = line.split_once("-->") else {
            continue;
        };
        let end_text = b.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (parse_time(a), parse_time(end_text)) else {
            continue;
        };
        let mut body = Vec::new();
        while let Some(l) = lines.peek() {
            if l.trim().is_empty() {
                break;
            }
            body.push(*l);
            lines.next();
        }
        let (text, italic) = clean(&body.join("\n"));
        if !text.is_empty() {
            out.push(Cue {
                start,
                end,
                text,
                italic,
            });
        }
    }
    out.sort_by(|x, y| x.start.total_cmp(&y.start));
    out
}

/// Markup → plain text: VTT / Pango tags (`<i>`, `<b>`, `<c.x>`, `<font …>`) and ASS
/// overrides (`{\i1}`) dropped, entities decoded; italic when the whole cue is.
pub fn clean(raw: &str) -> (String, bool) {
    let mut out = String::with_capacity(raw.len());
    let mut italic_chars = 0usize;
    let mut plain_chars = 0usize;
    let mut italic = false;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' => {
                let mut tag = String::new();
                for d in chars.by_ref() {
                    if d == '>' {
                        break;
                    }
                    tag.push(d);
                }
                let name = tag.trim().to_ascii_lowercase();
                if name == "i" {
                    italic = true;
                } else if name == "/i" {
                    italic = false;
                } else if name == "br" || name == "br/" {
                    out.push('\n');
                }
            }
            '{' if chars.peek() == Some(&'\\') => {
                let mut tag = String::new();
                for d in chars.by_ref() {
                    if d == '}' {
                        break;
                    }
                    tag.push(d);
                }
                if tag.contains("\\i1") {
                    italic = true;
                } else if tag.contains("\\i0") {
                    italic = false;
                }
            }
            '&' => {
                let mut ent = String::new();
                let mut done = false;
                while let Some(&d) = chars.peek() {
                    if d == ';' {
                        chars.next();
                        done = true;
                        break;
                    }
                    if ent.len() > 8 || !(d.is_ascii_alphanumeric() || d == '#') {
                        break;
                    }
                    ent.push(d);
                    chars.next();
                }
                let decoded = match (done, ent.as_str()) {
                    (true, "amp") => Some('&'),
                    (true, "lt") => Some('<'),
                    (true, "gt") => Some('>'),
                    (true, "quot") => Some('"'),
                    (true, "apos") => Some('\''),
                    (true, "nbsp") => Some('\u{a0}'),
                    (true, e) if e.starts_with('#') => {
                        let n = e.trim_start_matches('#');
                        let v = if let Some(h) = n.strip_prefix(['x', 'X']) {
                            u32::from_str_radix(h, 16).ok()
                        } else {
                            n.parse().ok()
                        };
                        v.and_then(char::from_u32)
                    }
                    _ => None,
                };
                match decoded {
                    Some(ch) => out.push(ch),
                    None => {
                        out.push('&');
                        out.push_str(&ent);
                        if done {
                            out.push(';');
                        }
                    }
                }
            }
            c => {
                if !c.is_whitespace() {
                    if italic {
                        italic_chars += 1;
                    } else {
                        plain_chars += 1;
                    }
                }
                out.push(c);
            }
        }
    }
    let text = out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (text, italic_chars > 0 && plain_chars == 0)
}

/// The cues showing at `pos` (seconds), in order.
pub fn at(cues: &[Cue], pos: f64) -> Vec<&Cue> {
    cues.iter()
        .filter(|c| c.start <= pos && pos < c.end)
        .collect()
}

/// The next time after `pos` at which what shows changes (a cue starts or ends).
pub fn next_edge(cues: &[Cue], pos: f64) -> Option<f64> {
    cues.iter()
        .flat_map(|c| [c.start, c.end])
        .filter(|t| *t > pos + 1e-3)
        .min_by(|a, b| a.total_cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vtt_cues_markup_and_timing() {
        let vtt = "WEBVTT\n\n1\n00:00:00.500 --> 00:00:30.000\nThe sun comes up\n\n2\n00:00:30.500 --> 00:01:10.000 line:5%\n<i>A second line</i>, still &amp; on\n\n3\n00:01:12.000 --> 00:01:14.000\n<i>All of it</i>\n<i>in italics</i>\n";
        let cues = parse_vtt(vtt);
        assert_eq!(cues.len(), 3);
        assert_eq!((cues[0].start, cues[0].end), (0.5, 30.0));
        assert_eq!(cues[1].text, "A second line, still & on");
        assert!(!cues[1].italic);
        assert!(cues[2].italic);
        assert_eq!(cues[2].text, "All of it\nin italics");
        assert_eq!(at(&cues, 10.0).len(), 1);
        assert!(at(&cues, 30.2).is_empty());
        assert_eq!(next_edge(&cues, 10.0), Some(30.0));
        assert_eq!(next_edge(&cues, 30.2), Some(30.5));
        assert_eq!(next_edge(&cues, 80.0), None);
    }

    #[test]
    fn pango_and_ass_markup() {
        assert_eq!(
            clean("<b>Bold</b> &lt;3 &#x41;"),
            ("Bold <3 A".to_string(), false)
        );
        assert_eq!(clean("{\\i1}Whisper{\\i0}"), ("Whisper".to_string(), true));
        assert_eq!(clean("a<br>b"), ("a\nb".to_string(), false));
        assert_eq!(clean("Tom & Jerry"), ("Tom & Jerry".to_string(), false));
    }
}
