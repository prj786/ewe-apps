//! CSV / TSV for the table view, ported line for line from 0.8.1's
//! `apps/viewer/src/lib/csv.ts` (its vitest cases are the tests below): RFC 4180
//! quoting (doubled quotes, newlines inside quotes), CRLF and lone CR line
//! ends, a UTF-8 BOM, and the delimiter guessed from the first lines when the
//! caller does not know it.
//!
//! Not the `csv` crate: it skips blank lines and treats a quote in the middle
//! of a field as text, and 0.8.1 did neither (`"\n"` is one row with one empty
//! field; `a"b,c"d` is one field) — the old parser is the spec.
//!
//! [`parse_bounded`] keeps the text of the first rows only and counts the rest,
//! so a 30 MB file costs what its first screens cost.

/// The delimiters a guess chooses from, in the order they are tried.
pub const CANDIDATES: [char; 4] = [',', ';', '\t', '|'];

/// A parsed table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
    pub delimiter: char,
    /// The widest row (of every row, kept or not).
    pub columns: usize,
    /// Every row in the text, kept or not.
    pub total: usize,
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    // `split(/\r\n|\n|\r/)`
    let mut rest = text;
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        match rest.find(['\r', '\n']) {
            Some(i) => {
                let line = &rest[..i];
                let skip = if rest[i..].starts_with("\r\n") { 2 } else { 1 };
                rest = &rest[i + skip..];
                Some(line)
            }
            None => {
                done = true;
                Some(rest)
            }
        }
    })
}

fn count_outside_quotes(line: &str, d: char) -> usize {
    let mut n = 0;
    let mut quoted = false;
    for ch in line.chars() {
        if ch == '"' {
            quoted = !quoted;
        } else if ch == d && !quoted {
            n += 1;
        }
    }
    n
}

/// Pick the delimiter whose count is the same on most of the first rows (and
/// highest when tied). Quoted sections are skipped while counting.
pub fn guess_delimiter(text: &str, sample_lines: usize) -> char {
    let sample: Vec<&str> = lines(text)
        .filter(|l| !l.trim().is_empty())
        .take(sample_lines)
        .collect();
    if sample.is_empty() {
        return ',';
    }
    let mut best = ',';
    let mut best_score: i64 = -1;
    for d in CANDIDATES {
        let counts: Vec<usize> = sample.iter().map(|l| count_outside_quotes(l, d)).collect();
        let first = counts[0];
        if first == 0 {
            continue;
        }
        let consistent = counts.iter().filter(|c| **c == first).count();
        let score = (consistent * 1000 + first) as i64;
        if score > best_score {
            best_score = score;
            best = d;
        }
    }
    best
}

/// `parseCsv(text, delimiter?)`: every row.
pub fn parse(text: &str, delimiter: Option<char>) -> Table {
    parse_bounded(text, delimiter, usize::MAX)
}

/// The same parse keeping the cells of the first `keep` rows; `total` and
/// `columns` still count every row.
pub fn parse_bounded(text: &str, delimiter: Option<char>, keep: usize) -> Table {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let d = delimiter.unwrap_or_else(|| guess_delimiter(text, 20));
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut width = 0usize;
    let mut field = String::new();
    // the field has characters (kept or not): `field !== ''` at the end
    let mut filled = false;
    let mut total = 0usize;
    let mut columns = 0usize;
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut end_row = |row: &mut Vec<String>, width: &mut usize, total: &mut usize| {
        columns = columns.max(*width);
        if *total < keep {
            rows.push(std::mem::take(row));
        } else {
            row.clear();
        }
        *width = 0;
        *total += 1;
    };
    while let Some(ch) = chars.next() {
        let keeping = total < keep;
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    filled = true;
                    if keeping {
                        field.push('"');
                    }
                    continue;
                }
                quoted = false;
                continue;
            }
            filled = true;
            if keeping {
                field.push(ch);
            }
            continue;
        }
        if ch == '"' {
            quoted = true;
            continue;
        }
        if ch == d {
            if keeping {
                row.push(std::mem::take(&mut field));
            }
            filled = false;
            width += 1;
            continue;
        }
        if ch == '\r' || ch == '\n' {
            if keeping {
                row.push(std::mem::take(&mut field));
            }
            filled = false;
            width += 1;
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            end_row(&mut row, &mut width, &mut total);
            continue;
        }
        filled = true;
        if keeping {
            field.push(ch);
        }
    }
    // the field in progress, or a row with fields already (`field !== '' || row.length > 0`)
    if filled || width > 0 {
        if total < keep {
            row.push(field);
        }
        width += 1;
        end_row(&mut row, &mut width, &mut total);
    }
    Table {
        rows,
        delimiter: d,
        columns,
        total,
    }
}

/// Spreadsheet-style column names: A…Z, AA…AZ, BA…
pub fn column_name(index: usize) -> String {
    let mut s = Vec::new();
    let mut n = index as i64;
    loop {
        s.push(b'A' + (n % 26) as u8);
        n = n / 26 - 1;
        if n < 0 {
            break;
        }
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(t: &[&[&str]]) -> Vec<Vec<String>> {
        t.iter()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect()
    }

    // csv.test.ts, case by case

    #[test]
    fn parses_plain_rows_and_a_trailing_newline() {
        let t = parse("a,b,c\n1,2,3\n", None);
        assert_eq!(t.rows, rows(&[&["a", "b", "c"], &["1", "2", "3"]]));
        assert_eq!(t.columns, 3);
        assert_eq!(t.delimiter, ',');
    }

    #[test]
    fn handles_quotes_doubled_quotes_and_newlines_inside_quotes() {
        let t = parse(
            "name,note\n\"Smith, John\",\"said \"\"hi\"\"\nthen left\"\n",
            None,
        );
        assert_eq!(
            t.rows,
            rows(&[
                &["name", "note"],
                &["Smith, John", "said \"hi\"\nthen left"]
            ])
        );
    }

    #[test]
    fn accepts_crlf_lone_cr_and_a_bom() {
        assert_eq!(
            parse("\u{feff}a,b\r\n1,2\r3,4", None).rows,
            rows(&[&["a", "b"], &["1", "2"], &["3", "4"]])
        );
    }

    #[test]
    fn keeps_empty_fields_and_ragged_rows() {
        let t = parse("a,,c\n1\n,,\n", None);
        assert_eq!(t.rows, rows(&[&["a", "", "c"], &["1"], &["", "", ""]]));
        assert_eq!(t.columns, 3);
    }

    #[test]
    fn guesses_semicolons_tabs_and_pipes() {
        assert_eq!(guess_delimiter("a;b;c\n1;2;3", 20), ';');
        assert_eq!(guess_delimiter("a\tb\n1\t2", 20), '\t');
        assert_eq!(guess_delimiter("a|b\n1|2", 20), '|');
        // the comma inside quotes does not count
        assert_eq!(guess_delimiter("\"x, y\";b\n1;2", 20), ';');
        assert_eq!(guess_delimiter("", 20), ',');
        assert_eq!(guess_delimiter("just one column\nanother", 20), ',');
        assert_eq!(parse("a\tb\n1\t2", None).delimiter, '\t');
        // German-style numbers with a decimal comma and semicolon separators
        assert_eq!(
            parse("x;y\n1,5;2,5", None).rows,
            rows(&[&["x", "y"], &["1,5", "2,5"]])
        );
    }

    #[test]
    fn empty_input_is_no_rows() {
        assert_eq!(parse("", None).rows, Vec::<Vec<String>>::new());
        assert_eq!(parse("\n", None).rows, rows(&[&[""]]));
    }

    #[test]
    fn names_columns_like_a_spreadsheet() {
        assert_eq!(column_name(0), "A");
        assert_eq!(column_name(25), "Z");
        assert_eq!(column_name(26), "AA");
        assert_eq!(column_name(27), "AB");
        assert_eq!(column_name(51), "AZ");
        assert_eq!(column_name(52), "BA");
        assert_eq!(column_name(701), "ZZ");
        assert_eq!(column_name(702), "AAA");
    }

    // the port's own

    #[test]
    fn a_bounded_parse_counts_what_it_drops() {
        let text: String = (0..10).map(|i| format!("{i},x\n")).collect();
        let t = parse_bounded(&text, None, 3);
        assert_eq!(t.rows.len(), 3);
        assert_eq!(t.total, 10);
        assert_eq!(t.columns, 2);
        let wide = parse_bounded("a\nb\nc,d,e,f\n", None, 1);
        assert_eq!(
            wide.columns, 4,
            "a wide row past the kept ones still counts"
        );
        assert_eq!(parse("a,b\n", Some('\t')).rows, rows(&[&["a,b"]]));
    }

    #[test]
    fn a_quote_inside_a_field_toggles_as_before() {
        assert_eq!(parse("a\"b,c\"d,e", None).rows, rows(&[&["ab,cd", "e"]]));
    }
}
