//! Number formats: what a spreadsheet cell shows for its value, as 0.8.1 showed
//! it (SheetJS's `cell.w`, from its SSF formatter): "General" exactly as SSF
//! writes it (`6.10` → `6.1`, eleven characters at most, then exponents), and
//! the format codes people meet — `0.00`, `#,##0`, `0%`, `0.00E+00`,
//! `"$"#,##0.00;[Red]-"$"#,##0.00`, `# ?/?`, dates and times (`m/d/yy`,
//! `d-mmm-yy`, `yyyy-mm-dd hh:mm`, `[h]:mm:ss`, AM/PM) — sections by sign, colours
//! and conditions dropped, `[$€-407]` as its symbol.
//!
//! Dates are Excel serials (days since 1899-12-30, 1900's phantom 29 February
//! kept as SSF keeps it; `date1904` workbooks shifted by 1462 days).

/// The format a built-in number format id stands for (ECMA-376 18.8.30, SSF's table).
pub fn builtin(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 => "\"$\"#,##0_);\\(\"$\"#,##0\\)",
        6 => "\"$\"#,##0_);[Red]\\(\"$\"#,##0\\)",
        7 => "\"$\"#,##0.00_);\\(\"$\"#,##0.00\\)",
        8 => "\"$\"#,##0.00_);[Red]\\(\"$\"#,##0.00\\)",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "m/d/yy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yy h:mm",
        37 => "#,##0 ;(#,##0)",
        38 => "#,##0 ;[Red](#,##0)",
        39 => "#,##0.00;(#,##0.00)",
        40 => "#,##0.00;[Red](#,##0.00)",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mmss.0",
        48 => "##0.0E+0",
        49 => "@",
        // SSF's defaults for the locale-dependent ids a file may leave undefined
        27..=31 | 50..=58 => "m/d/yy",
        41 => "_(* #,##0_);_(* \\(#,##0\\);_(* \"-\"_);_(@_)",
        42 => "_(\"$\"* #,##0_);_(\"$\"* \\(#,##0\\);_(\"$\"* \"-\"_);_(@_)",
        43 => "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)",
        44 => "_(\"$\"* #,##0.00_);_(\"$\"* \\(#,##0.00\\);_(\"$\"* \"-\"??_);_(@_)",
        59 => "t0",
        60 => "t0.00",
        61 => "t#,##0",
        62 => "t#,##0.00",
        67 => "t0%",
        68 => "t0.00%",
        69 => "t# ?/?",
        70 => "t# ??/??",
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// JavaScript's number-to-string, as SSF calls it
// ---------------------------------------------------------------------------

/// Round a digit string up by one in its last place; `true` when it grew a digit.
fn bump(digits: &mut Vec<u8>) -> bool {
    for d in digits.iter_mut().rev() {
        if *d == b'9' {
            *d = b'0';
        } else {
            *d += 1;
            return false;
        }
    }
    digits.insert(0, b'1');
    true
}

/// `Number.prototype.toFixed(d)`: a tie goes to the larger magnitude (Rust's
/// formatting would round it to even), decided on the exact expansion.
fn to_fixed(v: f64, digits: usize) -> String {
    let exact = format!("{:.*}", digits + 30, v.abs());
    let (int, frac) = exact.split_once('.').unwrap_or((&exact, ""));
    let mut ds: Vec<u8> = int.bytes().chain(frac.bytes().take(digits)).collect();
    if frac.as_bytes().get(digits).is_some_and(|d| *d >= b'5') {
        bump(&mut ds);
    }
    let cut = ds.len() - digits;
    let mut out = String::new();
    if v.is_sign_negative() && v != 0.0 {
        out.push('-');
    }
    out.push_str(std::str::from_utf8(&ds[..cut]).unwrap_or("0"));
    if digits > 0 {
        out.push('.');
        out.push_str(std::str::from_utf8(&ds[cut..]).unwrap_or(""));
    }
    out
}

/// The first `p` significant digits of |v| (a tie rounds up) and the exponent.
fn significant(v: f64, p: usize) -> (Vec<u8>, i32) {
    if v == 0.0 {
        return (vec![b'0'; p], 0);
    }
    let exact = format!("{:.*e}", p + 30, v.abs());
    let (mant, e) = exact.split_once('e').unwrap_or((&exact, "0"));
    let mut e: i32 = e.parse().unwrap_or(0);
    let all: Vec<u8> = mant.bytes().filter(u8::is_ascii_digit).collect();
    let mut ds = all[..p.min(all.len())].to_vec();
    if all.get(p).is_some_and(|d| *d >= b'5') && bump(&mut ds) {
        ds.pop();
        e += 1;
    }
    (ds, e)
}

/// `Number.prototype.toExponential(d)`: "1.23457e+21".
fn to_exponential(v: f64, digits: usize) -> String {
    let (ds, e) = significant(v, digits + 1);
    let mut out = String::new();
    if v < 0.0 {
        out.push('-');
    }
    out.push(ds[0] as char);
    if digits > 0 {
        out.push('.');
        out.push_str(std::str::from_utf8(&ds[1..]).unwrap_or(""));
    }
    out.push('e');
    out.push(if e < 0 { '-' } else { '+' });
    out.push_str(&e.abs().to_string());
    out
}

/// `Number.prototype.toPrecision(p)`.
fn to_precision(v: f64, p: usize) -> String {
    let p = p.max(1);
    if v == 0.0 {
        return to_fixed(0.0, p - 1);
    }
    let (_, e) = significant(v, p);
    if e < -6 || e >= p as i32 {
        to_exponential(v, p - 1)
    } else {
        to_fixed(v, (p as i32 - 1 - e).max(0) as usize)
    }
}

/// `SSF_strip_decimal`: "1.500" → "1.5", "2.000" → "2".
fn strip_decimal(o: &str) -> String {
    let Some(dot) = o.find('.') else {
        return o.to_string();
    };
    let frac = o[dot + 1..].trim_end_matches('0');
    if frac.is_empty() || !frac.chars().all(|c| c.is_ascii_digit()) {
        if o[dot + 1..].chars().all(|c| c.is_ascii_digit()) {
            return o[..dot].to_string();
        }
        return o.to_string();
    }
    format!("{}.{frac}", &o[..dot])
}

/// `SSF_normalize_exp`: "1.50E+5" → "1.5E+05".
fn normalize_exp(o: &str) -> String {
    let Some(e) = o.find('E') else {
        return o.to_string();
    };
    let (mant, exp) = (&o[..e], &o[e + 1..]);
    let mant = if mant.contains('.') {
        strip_decimal(mant)
    } else {
        mant.to_string()
    };
    let exp = match exp.as_bytes() {
        [s @ (b'+' | b'-'), d] => format!("{}0{}", *s as char, *d as char),
        _ => exp.to_string(),
    };
    format!("{mant}E{exp}")
}

/// "General" for a number, as SSF writes it (`SSF_general`).
pub fn general(v: f64) -> String {
    if !v.is_finite() {
        return if v.is_nan() { "#NUM!" } else { "#DIV/0!" }.into();
    }
    if v.fract() == 0.0 && v.abs() < 2_147_483_648.0 {
        return format!("{}", v as i64);
    }
    let big = (v.abs().log10()).floor() as i32;
    let w = if v < 0.0 { 12 } else { 11 };
    let o = if (-4..=-1).contains(&big) {
        to_precision(v, (10 + big) as usize)
    } else if big.abs() <= 9 {
        let o = strip_decimal(&to_fixed(v, 12));
        if o.len() <= w {
            o
        } else {
            let o = to_precision(v, 10);
            if o.len() <= w {
                o
            } else {
                to_exponential(v, 5)
            }
        }
    } else if big == 10 {
        to_fixed(v, 10).chars().take(12).collect()
    } else {
        let o = strip_decimal(&to_fixed(v, 11));
        if o.len() > w || o == "0" || o == "-0" {
            to_precision(v, 6)
        } else {
            o
        }
    };
    strip_decimal(&normalize_exp(&o.to_uppercase()))
}

// ---------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------

/// A serial's calendar date and time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DateParts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// 0 = Sunday.
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// What is left of the second (0–1).
    pub sub: f64,
    /// Whole days and seconds, for the elapsed-time codes.
    pub days: i64,
    pub seconds: i64,
}

/// An Excel serial as a date (`SSF_parse_date_code`); `None` out of range.
pub fn date_parts(serial: f64, date1904: bool) -> Option<DateParts> {
    if !serial.is_finite() || !(0.0..2_958_466.0).contains(&serial) {
        return None;
    }
    let mut date = serial.floor() as i64;
    let mut time = (86400.0 * (serial - serial.floor())).floor() as i64;
    let mut sub = 86400.0 * (serial - serial.floor()) - time as f64;
    if sub > 0.9999 {
        sub = 0.0;
        time += 1;
        if time == 86400 {
            time = 0;
            date += 1;
        }
    }
    let elapsed_days = date;
    if date1904 {
        date += 1462;
    }
    let (year, month, day, weekday) = if date == 60 {
        // the 29th of February 1900 that never was
        (1900, 2, 29, 3)
    } else if date == 0 {
        (1900, 1, 0, 6)
    } else {
        let d = if date > 60 { date - 1 } else { date };
        let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 31)?;
        let when = base.checked_add_signed(chrono::Duration::days(d))?;
        use chrono::Datelike;
        let mut weekday = when.weekday().num_days_from_sunday();
        if date < 60 {
            weekday = (weekday + 6) % 7;
        }
        (when.year(), when.month(), when.day(), weekday)
    };
    Some(DateParts {
        year,
        month,
        day,
        weekday,
        hour: (time / 3600) as u32,
        minute: (time / 60 % 60) as u32,
        second: (time % 60) as u32,
        sub,
        days: elapsed_days,
        seconds: time,
    })
}

/// A calendar date and time as an Excel serial (ISO cells, `t="d"`).
pub fn serial_of(dt: chrono::NaiveDateTime, date1904: bool) -> f64 {
    let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)
        .unwrap_or_default()
        .and_hms_opt(0, 0, 0)
        .unwrap_or_default();
    let mut v = (dt - base).num_milliseconds() as f64 / 86_400_000.0;
    if v < 61.0 {
        v -= 1.0;
    }
    if date1904 {
        v -= 1462.0;
    }
    v
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

// ---------------------------------------------------------------------------
// Format codes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Lit(String),
    /// '0', '#' or '?'.
    Digit(char),
    Dot,
    /// A ',' among the digits (thousands) or after them (÷ 1000).
    Comma,
    Percent,
    /// "E+" / "E-".
    Exp(bool),
    Slash,
    At,
    /// A date or time code, lower case: "yyyy", "m", "mmm", "h", "ss", "am/pm", "[h]", ".00".
    Date(String),
}

/// Split a code into its sections (`;` outside quotes, escapes and brackets).
fn sections(code: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = code.chars();
    let mut quoted = false;
    let mut bracket = false;
    while let Some(c) = chars.next() {
        let cur = out.last_mut().expect("one section at least");
        match c {
            '"' if !bracket => {
                quoted = !quoted;
                cur.push(c);
            }
            '\\' | '_' | '*' if !quoted && !bracket => {
                cur.push(c);
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            '[' if !quoted => {
                bracket = true;
                cur.push(c);
            }
            ']' if !quoted => {
                bracket = false;
                cur.push(c);
            }
            ';' if !quoted && !bracket => out.push(String::new()),
            _ => cur.push(c),
        }
    }
    out
}

fn tokens(section: &str) -> Vec<Tok> {
    let chars: Vec<char> = section.chars().collect();
    let mut out: Vec<Tok> = Vec::new();
    let lit = |out: &mut Vec<Tok>, s: &str| match out.last_mut() {
        Some(Tok::Lit(l)) => l.push_str(s),
        _ => out.push(Tok::Lit(s.to_string())),
    };
    let mut i = 0;
    let mut seen_digit = false;
    while i < chars.len() {
        let c = chars[i];
        let lower = c.to_ascii_lowercase();
        match c {
            '"' => {
                let end = chars[i + 1..]
                    .iter()
                    .position(|c| *c == '"')
                    .map_or(chars.len(), |p| i + 1 + p);
                let s: String = chars[i + 1..end].iter().collect();
                lit(&mut out, &s);
                i = end + 1;
                continue;
            }
            '\\' => {
                if let Some(n) = chars.get(i + 1) {
                    lit(&mut out, &n.to_string());
                }
                i += 2;
                continue;
            }
            '_' => {
                // the width of the next character: a space
                lit(&mut out, " ");
                i += 2;
                continue;
            }
            '*' => {
                // fill with the next character: nothing in a cell of no width
                i += 2;
                continue;
            }
            '[' => {
                let end = chars[i..]
                    .iter()
                    .position(|c| *c == ']')
                    .map_or(chars.len(), |p| i + p);
                let inner: String = chars[i + 1..end.min(chars.len())].iter().collect();
                let l = inner.to_ascii_lowercase();
                if !l.is_empty() && l.chars().all(|c| c == 'h') {
                    out.push(Tok::Date("[h]".into()));
                } else if !l.is_empty() && l.chars().all(|c| c == 'm') {
                    out.push(Tok::Date("[m]".into()));
                } else if !l.is_empty() && l.chars().all(|c| c == 's') {
                    out.push(Tok::Date("[s]".into()));
                } else if let Some(cur) = inner.strip_prefix('$') {
                    // [$€-407]: the symbol before the locale
                    let sym = cur.split('-').next().unwrap_or("");
                    lit(&mut out, sym);
                }
                // colours and conditions show nothing
                i = end + 1;
                continue;
            }
            '0' | '#' | '?' => {
                seen_digit = true;
                out.push(Tok::Digit(c));
            }
            '.' => {
                // ".0" after seconds is a fraction of a second
                let after_secs =
                    matches!(out.last(), Some(Tok::Date(d)) if d.starts_with('s') || d == "[s]");
                if after_secs && chars.get(i + 1) == Some(&'0') {
                    let mut n = 0;
                    while chars.get(i + 1 + n) == Some(&'0') {
                        n += 1;
                    }
                    out.push(Tok::Date(format!(".{}", "0".repeat(n))));
                    i += 1 + n;
                    continue;
                }
                out.push(Tok::Dot);
            }
            ',' => out.push(Tok::Comma),
            '%' => out.push(Tok::Percent),
            '/' if seen_digit => out.push(Tok::Slash),
            '@' => out.push(Tok::At),
            'E' | 'e' if matches!(chars.get(i + 1), Some('+') | Some('-')) && seen_digit => {
                out.push(Tok::Exp(chars[i + 1] == '+'));
                i += 2;
                continue;
            }
            _ if lower == 'a'
                && section[section.char_indices().nth(i).map_or(0, |(b, _)| b)..]
                    .to_ascii_lowercase()
                    .starts_with("am/pm") =>
            {
                out.push(Tok::Date("am/pm".into()));
                i += 5;
                continue;
            }
            _ if lower == 'a'
                && section[section.char_indices().nth(i).map_or(0, |(b, _)| b)..]
                    .to_ascii_lowercase()
                    .starts_with("a/p") =>
            {
                out.push(Tok::Date("a/p".into()));
                i += 3;
                continue;
            }
            _ if matches!(lower, 'y' | 'm' | 'd' | 'h' | 's') => {
                let mut n = 1;
                while chars.get(i + n).map(char::to_ascii_lowercase) == Some(lower) {
                    n += 1;
                }
                out.push(Tok::Date(lower.to_string().repeat(n)));
                i += n;
                continue;
            }
            'G' | 'g' if section.to_ascii_lowercase()[i..].starts_with("general") => {
                out.push(Tok::Date("general".into()));
                i += 7;
                continue;
            }
            _ => lit(&mut out, &c.to_string()),
        }
        i += 1;
    }
    out
}

fn is_date_tokens(toks: &[Tok]) -> bool {
    toks.iter()
        .any(|t| matches!(t, Tok::Date(d) if d != "general" && !d.starts_with('.')))
}

/// Whether a format code shows a date or a time (its cells hold serials).
pub fn is_date_format(code: &str) -> bool {
    if code.eq_ignore_ascii_case("general") {
        return false;
    }
    sections(code)
        .first()
        .is_some_and(|s| is_date_tokens(&tokens(s)))
}

/// A cell's text: its value through its format code.
pub fn format(code: &str, v: f64, date1904: bool) -> String {
    let code = code
        .strip_prefix('t')
        .filter(|_| code.len() > 1 && code.as_bytes()[1] != b'"')
        .unwrap_or(code);
    if code.is_empty() || code.eq_ignore_ascii_case("general") {
        return general(v);
    }
    let secs = sections(code);
    // `choose_fmt`: positive; negative; zero; text
    let has_text = secs.last().is_some_and(|s| s.contains('@'));
    if has_text && secs.len() == 1 {
        // "@" alone: a number shows as General
        return general(v);
    }
    let numeric: Vec<&String> = if has_text {
        secs[..secs.len() - 1].iter().collect()
    } else {
        secs.iter().collect()
    };
    let (sec, negative_own) = match numeric.len() {
        0 => return general(v),
        1 => (numeric[0], false),
        2 => {
            if v < 0.0 {
                (numeric[1], true)
            } else {
                (numeric[0], false)
            }
        }
        _ => {
            if v > 0.0 {
                (numeric[0], false)
            } else if v < 0.0 {
                (numeric[1], true)
            } else {
                (numeric[2], false)
            }
        }
    };
    let toks = tokens(sec);
    if toks
        .iter()
        .any(|t| matches!(t, Tok::Date(d) if d == "general"))
    {
        let g = general(if negative_own { v.abs() } else { v });
        return toks
            .iter()
            .map(|t| match t {
                Tok::Date(d) if d == "general" => g.clone(),
                Tok::Lit(l) => l.clone(),
                _ => String::new(),
            })
            .collect();
    }
    if is_date_tokens(&toks) {
        return match date_parts(v, date1904) {
            Some(p) => date_text(&toks, &p),
            None => "#".repeat(8),
        };
    }
    if !v.is_finite() {
        return if v.is_nan() { "#NUM!" } else { "#DIV/0!" }.into();
    }
    let value = if negative_own { v.abs() } else { v };
    number_text(&toks, value)
}

/// A text cell through the text section of its format ("@" or a fourth section).
pub fn format_text(code: &str, text: &str) -> String {
    let secs = sections(code);
    let sec = match secs.len() {
        4 => &secs[3],
        n if n > 0 && secs[n - 1].contains('@') => &secs[n - 1],
        _ => return text.to_string(),
    };
    tokens(sec)
        .iter()
        .map(|t| match t {
            Tok::At => text.to_string(),
            Tok::Lit(l) => l.clone(),
            _ => String::new(),
        })
        .collect()
}

fn date_text(toks: &[Tok], p: &DateParts) -> String {
    let twelve = toks
        .iter()
        .any(|t| matches!(t, Tok::Date(d) if d == "am/pm" || d == "a/p"));
    let has_sub = toks
        .iter()
        .any(|t| matches!(t, Tok::Date(d) if d.starts_with('.')));
    // seconds round to the nearest unless a fraction is shown
    let mut p = *p;
    if !has_sub && p.sub >= 0.5 {
        p.sub = 0.0;
        p.second += 1;
        p.seconds += 1;
        if p.second == 60 {
            p.second = 0;
            p.minute += 1;
            if p.minute == 60 {
                p.minute = 0;
                p.hour += 1;
            }
        }
    }
    let date_toks: Vec<(usize, &str)> = toks
        .iter()
        .enumerate()
        .filter_map(|(i, t)| match t {
            Tok::Date(d) => Some((i, d.as_str())),
            _ => None,
        })
        .collect();
    // "m" is minutes right after hours or right before seconds
    let minutes = |i: usize| -> bool {
        let at = date_toks.iter().position(|(j, _)| *j == i).unwrap_or(0);
        let before = at
            .checked_sub(1)
            .map(|k| date_toks[k].1)
            .is_some_and(|d| d.starts_with('h') || d == "[h]");
        let after = date_toks
            .get(at + 1)
            .is_some_and(|(_, d)| d.starts_with('s') || *d == "[s]");
        before || after
    };
    let mut out = String::new();
    for (i, t) in toks.iter().enumerate() {
        match t {
            Tok::Lit(l) => out.push_str(l),
            Tok::Date(d) => {
                let s = match d.as_str() {
                    "y" | "yy" => format!("{:02}", p.year.rem_euclid(100)),
                    d if d.starts_with('y') => format!("{:04}", p.year),
                    "m" if minutes(i) => p.minute.to_string(),
                    "mm" if minutes(i) => format!("{:02}", p.minute),
                    "m" => p.month.to_string(),
                    "mm" => format!("{:02}", p.month),
                    "mmm" => MONTHS[(p.month as usize + 11) % 12][..3].to_string(),
                    "mmmmm" => MONTHS[(p.month as usize + 11) % 12][..1].to_string(),
                    d if d.starts_with("mmm") => MONTHS[(p.month as usize + 11) % 12].to_string(),
                    "d" => p.day.to_string(),
                    "dd" => format!("{:02}", p.day),
                    "ddd" => DAYS[p.weekday as usize % 7][..3].to_string(),
                    d if d.starts_with("ddd") => DAYS[p.weekday as usize % 7].to_string(),
                    "h" | "hh" => {
                        let h = if twelve {
                            match p.hour % 12 {
                                0 => 12,
                                h => h,
                            }
                        } else {
                            p.hour
                        };
                        if d == "hh" {
                            format!("{h:02}")
                        } else {
                            h.to_string()
                        }
                    }
                    d if d.starts_with('h') => format!("{:02}", p.hour),
                    "s" => p.second.to_string(),
                    d if d.starts_with('s') => format!("{:02}", p.second),
                    "[h]" => (p.days * 24 + p.seconds / 3600).to_string(),
                    "[m]" => (p.days * 1440 + p.seconds / 60).to_string(),
                    "[s]" => (p.days * 86400 + p.seconds).to_string(),
                    "am/pm" => if p.hour < 12 { "AM" } else { "PM" }.into(),
                    "a/p" => if p.hour < 12 { "A" } else { "P" }.into(),
                    d if d.starts_with('.') => {
                        let n = d.len() - 1;
                        let frac = format!("{:.*}", n, p.sub);
                        frac.trim_start_matches('0').to_string()
                    }
                    other => other.to_string(),
                };
                out.push_str(&s);
            }
            Tok::Dot => out.push('.'),
            Tok::Comma => out.push(','),
            Tok::Percent => out.push('%'),
            Tok::Slash => out.push('/'),
            Tok::Digit(c) => out.push(*c),
            Tok::Exp(_) | Tok::At => {}
        }
    }
    out
}

/// `x` rounded half away from zero at `decimals`, as Excel shows it (15
/// significant digits first): the integer and fraction digit strings.
fn round_digits(x: f64, decimals: usize) -> (String, String) {
    let x = x.abs();
    let sci = format!("{x:.14e}");
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: Vec<u8> = mant
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| b - b'0')
        .collect();
    // the value is 0.d1d2d3… × 10^(exp + 1)
    let point = exp + 1;
    let keep = point + decimals as i32;
    let mut kept: Vec<u8> = if keep <= 0 {
        Vec::new()
    } else {
        digits.iter().copied().take(keep as usize).collect()
    };
    while (kept.len() as i32) < keep {
        kept.push(0);
    }
    let next = if keep < 0 {
        0
    } else {
        digits.get(keep as usize).copied().unwrap_or(0)
    };
    let mut point = point;
    if next >= 5 && keep >= 0 {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, 1);
                point += 1;
                break;
            }
            i -= 1;
            if kept[i] == 9 {
                kept[i] = 0;
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    let to_s = |d: &[u8]| d.iter().map(|d| (b'0' + d) as char).collect::<String>();
    let int_len = point.max(0) as usize;
    let (int, frac) = if kept.len() as i32 >= point && point > 0 {
        (to_s(&kept[..int_len]), to_s(&kept[int_len..]))
    } else if point <= 0 {
        let mut f = "0".repeat((-point) as usize);
        f.push_str(&to_s(&kept));
        (String::new(), f[..decimals.min(f.len())].to_string())
    } else {
        (to_s(&kept), String::new())
    };
    let int = int.trim_start_matches('0').to_string();
    let mut frac = frac;
    frac.truncate(decimals);
    while frac.len() < decimals {
        frac.push('0');
    }
    (int, frac)
}

fn group(int: &str) -> String {
    let b = int.as_bytes();
    let mut out = String::with_capacity(b.len() + b.len() / 3);
    for (i, c) in b.iter().enumerate() {
        if i > 0 && (b.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(*c as char);
    }
    out
}

fn number_text(toks: &[Tok], v: f64) -> String {
    if toks.iter().any(|t| matches!(t, Tok::Slash)) {
        return fraction_text(toks, v);
    }
    let negative = v < 0.0;
    let mut x = v.abs();
    let exp_at = toks.iter().position(|t| matches!(t, Tok::Exp(_)));
    let body = &toks[..exp_at.unwrap_or(toks.len())];
    let dot = body.iter().position(|t| matches!(t, Tok::Dot));
    let digit_idx: Vec<usize> = body
        .iter()
        .enumerate()
        .filter(|(_, t)| matches!(t, Tok::Digit(_)))
        .map(|(i, _)| i)
        .collect();
    let int_slots: Vec<usize> = digit_idx
        .iter()
        .copied()
        .filter(|i| dot.is_none_or(|d| *i < d))
        .collect();
    let frac_slots: Vec<usize> = digit_idx
        .iter()
        .copied()
        .filter(|i| dot.is_some_and(|d| *i > d))
        .collect();
    if digit_idx.is_empty() && exp_at.is_none() {
        // literals only ("-", a word): the sign is not shown either
        return toks
            .iter()
            .map(|t| match t {
                Tok::Lit(l) => l.clone(),
                Tok::Percent => "%".into(),
                _ => String::new(),
            })
            .collect();
    }
    for t in toks {
        if matches!(t, Tok::Percent) {
            x *= 100.0;
        }
    }
    // commas right after the last integer digit (before the dot or the end): ÷ 1000 each
    let last_int = int_slots.last().copied();
    let mut grouping = false;
    if let Some(li) = last_int {
        let mut k = li + 1;
        while let Some(Tok::Comma) = body.get(k) {
            if frac_slots.is_empty() || dot.is_some_and(|d| k < d) {
                x /= 1000.0;
            }
            k += 1;
        }
        grouping = body[..li]
            .iter()
            .enumerate()
            .any(|(i, t)| matches!(t, Tok::Comma) && int_slots.first().is_some_and(|f| i > *f));
    }
    let mut exp_val = 0i32;
    let mut exp_digits = 0;
    if let Some(e) = exp_at {
        exp_digits = toks[e + 1..]
            .iter()
            .take_while(|t| matches!(t, Tok::Digit(_)))
            .count();
        if x != 0.0 {
            let k = int_slots.len().max(1) as i32;
            let mut ev = x.log10().floor() as i32;
            if k > 1 {
                // engineering: "##0.0E+0" moves in steps of the integer digits
                ev = ev.div_euclid(k) * k;
            } else {
                ev -= int_slots.len() as i32 - 1;
            }
            exp_val = ev;
            x /= 10f64.powi(ev);
            let (int, _) = round_digits(x, frac_slots.len());
            if int.len() > int_slots.len().max(1) && k == 1 {
                exp_val += 1;
                x /= 10.0;
            }
        }
    }
    let (int, frac) = round_digits(x, frac_slots.len());
    let is_zero = int.is_empty() && frac.bytes().all(|b| b == b'0');
    let mut out_digits: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    // the integer: right to left into the slots, the rest into the first
    let zeros_min = int_slots
        .iter()
        .filter(|i| matches!(body[**i], Tok::Digit('0')))
        .count();
    if grouping {
        let mut s = int.clone();
        while s.len() < zeros_min {
            s.insert(0, '0');
        }
        if let Some(first) = int_slots.first() {
            out_digits.insert(*first, group(&s));
        }
        for i in int_slots.iter().skip(1) {
            out_digits.insert(*i, String::new());
        }
    } else {
        let mut ds: Vec<char> = int.chars().collect();
        for (n, slot) in int_slots.iter().enumerate().rev() {
            let s = if n == 0 {
                let rest: String = ds.drain(..).collect();
                if rest.is_empty() {
                    filler(&body[*slot])
                } else {
                    rest
                }
            } else {
                match ds.pop() {
                    Some(c) => c.to_string(),
                    None => filler(&body[*slot]),
                }
            };
            out_digits.insert(*slot, s);
        }
    }
    // the fraction: left to right; '#' and '?' drop trailing zeros
    let fchars: Vec<char> = frac.chars().collect();
    let mut last_needed = fchars.len();
    for (n, slot) in frac_slots.iter().enumerate().rev() {
        if fchars.get(n) == Some(&'0')
            && !matches!(body[*slot], Tok::Digit('0'))
            && n + 1 == last_needed
        {
            last_needed = n;
        } else {
            break;
        }
    }
    for (n, slot) in frac_slots.iter().enumerate() {
        let s = if n < last_needed {
            fchars.get(n).map_or("0".into(), |c| c.to_string())
        } else {
            match body[*slot] {
                Tok::Digit('?') => " ".into(),
                _ => String::new(),
            }
        };
        out_digits.insert(*slot, s);
    }
    let mut out = String::new();
    if negative && !is_zero {
        out.push('-');
    }
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            Tok::Lit(l) => out.push_str(l),
            Tok::Digit(_) => {
                if let Some(s) = out_digits.get(&i) {
                    out.push_str(s);
                }
            }
            Tok::Dot => out.push('.'),
            Tok::Comma => {}
            Tok::Percent => out.push('%'),
            Tok::Slash => out.push('/'),
            Tok::At => {}
            Tok::Exp(plus) => {
                out.push('E');
                if exp_val < 0 {
                    out.push('-');
                } else if *plus {
                    out.push('+');
                }
                out.push_str(&format!("{:0w$}", exp_val.abs(), w = exp_digits.max(1)));
                i += 1 + exp_digits;
                continue;
            }
            Tok::Date(_) => {}
        }
        i += 1;
    }
    out
}

fn filler(t: &Tok) -> String {
    match t {
        Tok::Digit('0') => "0".into(),
        Tok::Digit('?') => " ".into(),
        _ => String::new(),
    }
}

/// "# ?/?", "# ??/??", "?/?": the whole part, then the closest fraction with
/// a denominator of as many digits as the code gives it.
fn fraction_text(toks: &[Tok], v: f64) -> String {
    let slash = toks
        .iter()
        .position(|t| matches!(t, Tok::Slash))
        .unwrap_or(0);
    let den_digits = toks[slash + 1..]
        .iter()
        .take_while(|t| matches!(t, Tok::Digit(_)))
        .count()
        .max(1);
    let fixed_den: Option<u64> = None;
    let num_start = toks[..slash]
        .iter()
        .rposition(|t| !matches!(t, Tok::Digit(_)))
        .map_or(0, |p| p + 1);
    let has_whole = toks[..num_start].iter().any(|t| matches!(t, Tok::Digit(_)));
    let negative = v < 0.0;
    let x = v.abs();
    let max_den = 10u64.pow(den_digits as u32) - 1;
    let (whole, frac) = if has_whole {
        (x.trunc(), x.fract())
    } else {
        (0.0, x)
    };
    let (mut num, mut den) = (0u64, 1u64);
    let mut best = f64::MAX;
    let dens = fixed_den.map_or_else(|| (1..=max_den).collect::<Vec<_>>(), |d| vec![d]);
    for d in dens {
        let n = (frac * d as f64).round() as u64;
        let err = (frac - n as f64 / d as f64).abs();
        if err < best - 1e-12 {
            best = err;
            num = n;
            den = d;
        }
    }
    let mut whole = whole as u64;
    if has_whole && num == den {
        whole += 1;
        num = 0;
    }
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    if has_whole {
        if whole > 0 || num == 0 {
            out.push_str(&whole.to_string());
        }
        if num == 0 {
            return out;
        }
        if whole > 0 {
            out.push(' ');
        }
    }
    out.push_str(&format!("{num}/{den}"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_is_ssfs() {
        assert_eq!(general(6.1), "6.1");
        assert_eq!(general(6.10), "6.1");
        assert_eq!(general(4.76), "4.76");
        assert_eq!(general(6.0), "6");
        assert_eq!(general(-3.0), "-3");
        assert_eq!(general(0.1 + 0.2), "0.3");
        assert_eq!(general(1.0 / 3.0), "0.333333333");
        assert_eq!(general(123_456_789.123), "123456789.1");
        assert_eq!(general(12_345_678_901.0), "12345678901");
        assert_eq!(general(1e21), "1E+21");
        assert_eq!(general(1.5e-7), "0.00000015");
        assert_eq!(general(1.5e-12), "1.5E-12");
        assert_eq!(general(0.00012), "0.00012");
        assert_eq!(general(2_147_483_648.5), "2147483649");
    }

    #[test]
    fn number_codes() {
        assert_eq!(format("0", 4.5, false), "5");
        assert_eq!(format("0.00", 6.1, false), "6.10");
        assert_eq!(format("0.00", 1.005, false), "1.01");
        assert_eq!(format("#,##0", 1_234_567.0, false), "1,234,567");
        assert_eq!(format("#,##0.00", -1234.5, false), "-1,234.50");
        assert_eq!(format("0%", 0.256, false), "26%");
        assert_eq!(format("0.00%", 0.256, false), "25.60%");
        assert_eq!(format("0.00E+00", 12345.0, false), "1.23E+04");
        assert_eq!(format("0.00E+00", 0.00012, false), "1.20E-04");
        assert_eq!(format("##0.0E+0", 12345.0, false), "12.3E+3");
        assert_eq!(format("#.##", 0.5, false), ".5");
        assert_eq!(format("0.0#", 2.0, false), "2.0");
        assert_eq!(format("#,##0,", 1_234_567.0, false), "1,235");
        assert_eq!(format("000-00-0000", 123_456_789.0, false), "123-45-6789");
        assert_eq!(format("@", 3.0, false), "3");
    }

    #[test]
    fn sections_colours_and_currency() {
        let money = "\"$\"#,##0.00_);[Red]\\(\"$\"#,##0.00\\)";
        assert_eq!(format(money, 1234.5, false), "$1,234.50 ");
        assert_eq!(format(money, -1234.5, false), "($1,234.50)");
        assert_eq!(format(builtin(37).unwrap(), -5.0, false), "(5)");
        assert_eq!(format("[$€-407] #,##0.00", 3.5, false), "€ 3.50");
        assert_eq!(format("0;-0;\"zero\"", 0.0, false), "zero");
        assert_eq!(format("#,##0.00 \"kg\"", 12.0, false), "12.00 kg");
        assert_eq!(format_text("0;0;0;\"<\"@\">\"", "x"), "<x>");
    }

    #[test]
    fn fractions() {
        assert_eq!(format("# ?/?", 1.5, false), "1 1/2");
        assert_eq!(format("# ??/??", 0.333, false), "1/3");
        assert_eq!(format("# ?/?", 3.0, false), "3");
    }

    #[test]
    fn dates_and_times() {
        // 2024-03-05 = 45356
        assert_eq!(format("m/d/yy", 45356.0, false), "3/5/24");
        assert_eq!(format("yyyy-mm-dd", 45356.0, false), "2024-03-05");
        assert_eq!(format("d-mmm-yy", 45356.0, false), "5-Mar-24");
        assert_eq!(format("dddd, mmmm d", 45356.0, false), "Tuesday, March 5");
        assert_eq!(format("h:mm AM/PM", 45356.75, false), "6:00 PM");
        assert_eq!(format("hh:mm:ss", 0.5 + 1.0 / 86400.0, false), "12:00:01");
        assert_eq!(format("[h]:mm:ss", 1.5, false), "36:00:00");
        assert_eq!(format("mm:ss.0", 0.000_011_574, false), "00:01.0");
        assert_eq!(format("yyyy-mm-dd", 60.0, false), "1900-02-29");
        assert_eq!(format("yyyy-mm-dd", 1.0, true), "1904-01-02");
        assert!(is_date_format("m/d/yy"));
        assert!(is_date_format("[h]:mm"));
        assert!(!is_date_format("0.00"));
        assert!(!is_date_format("\"day\" 0"));
        assert!(!is_date_format("General"));
        let dt = chrono::NaiveDate::from_ymd_opt(2024, 3, 5)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        assert_eq!(serial_of(dt, false), 45356.5);
    }
}
