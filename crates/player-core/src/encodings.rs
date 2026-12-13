//! The encodings the Subtitle encoding menu offers — `@ewe/shared` `text.ts`
//! (`TEXT_ENCODINGS`, `encodingLabel`, `encodingShort`, `isEncoding`), ported.

/// The encodings files are still found in, in the order the menus show them: the WHATWG
/// name the decoder answers with, and words for it.
pub const TEXT_ENCODINGS: &[(&str, &str)] = &[
    ("UTF-8", "Unicode (UTF-8)"),
    ("UTF-16LE", "Unicode (UTF-16)"),
    ("UTF-16BE", "Unicode (UTF-16 big-endian)"),
    ("windows-1252", "Western European (Windows-1252)"),
    ("windows-1250", "Central European (Windows-1250)"),
    ("windows-1251", "Cyrillic (Windows-1251)"),
    ("KOI8-R", "Cyrillic (KOI8-R)"),
    ("windows-1253", "Greek (Windows-1253)"),
    ("windows-1254", "Turkish (Windows-1254)"),
    ("windows-1255", "Hebrew (Windows-1255)"),
    ("windows-1256", "Arabic (Windows-1256)"),
    ("windows-1257", "Baltic (Windows-1257)"),
    ("windows-1258", "Vietnamese (Windows-1258)"),
    ("windows-874", "Thai (Windows-874)"),
    ("GBK", "Chinese Simplified (GBK)"),
    ("Big5", "Chinese Traditional (Big5)"),
    ("Shift_JIS", "Japanese (Shift_JIS)"),
    ("EUC-JP", "Japanese (EUC-JP)"),
    ("EUC-KR", "Korean (EUC-KR)"),
];

/// `GBK` and `gb18030` decode the same (WHATWG): one entry stands for both.
fn norm(s: &str) -> String {
    let l = s.to_lowercase();
    if l == "gb18030" { "gbk".into() } else { l }
}

pub fn is_encoding(a: &str, b: &str) -> bool {
    norm(a) == norm(b)
}

/// Words for an encoding name ("windows-1251" → "Cyrillic (Windows-1251)").
pub fn encoding_label(name: &str) -> String {
    TEXT_ENCODINGS
        .iter()
        .find(|(n, _)| is_encoding(n, name))
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| name.to_string())
}

/// The short form ("windows-1251" → "Windows-1251", "Shift_JIS" stays).
pub fn encoding_short(name: &str) -> String {
    let label = encoding_label(name);
    match (label.rfind('('), label.ends_with(')')) {
        (Some(i), true) => label[i + 1..label.len() - 1].to_string(),
        _ => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(encoding_label("windows-1251"), "Cyrillic (Windows-1251)");
        assert_eq!(encoding_label("gb18030"), "Chinese Simplified (GBK)");
        assert_eq!(encoding_short("windows-1251"), "Windows-1251");
        assert_eq!(encoding_short("UTF-8"), "UTF-8");
        assert_eq!(encoding_short("x-mac"), "x-mac");
        assert!(is_encoding("GBK", "gb18030"));
    }
}
