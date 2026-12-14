//! `--key=value` launch flags a view may honour for the files given on that
//! command line (a flag's value is never a separate token). `lib/flags.ts`.

/// `--key=value` → `value`; a bare `--key` → `""`; absent → `None`.
pub fn value<'a>(flags: &'a [String], key: &str) -> Option<&'a str> {
    let bare = format!("--{key}");
    let prefix = format!("--{key}=");
    for f in flags {
        if *f == bare {
            return Some("");
        }
        if let Some(v) = f.strip_prefix(&prefix) {
            return Some(v);
        }
    }
    None
}

/// The flag's value as a number (`--page=3`), `None` when absent, empty or not a number.
pub fn number(flags: &[String], key: &str) -> Option<f64> {
    value(flags, key)
        .filter(|v| !v.is_empty())
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|n| n.is_finite())
}

/// Whether the flag was given at all.
pub fn has(flags: &[String], key: &str) -> bool {
    value(flags, key).is_some()
}

/// Every `--fill=field=value` (prefilling a PDF form), in order.
pub fn fills(flags: &[String]) -> Vec<(String, String)> {
    flags
        .iter()
        .filter_map(|f| f.strip_prefix("--fill="))
        .filter_map(|body| {
            let eq = body.find('=').filter(|&i| i > 0)?;
            Some((body[..eq].to_string(), body[eq + 1..].to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn values_numbers_and_fills() {
        let flags = f(&[
            "--page=3",
            "--night",
            "--zoom=x",
            "--fill=name=Ada",
            "--fill==bad",
            "--fill=agree=Yes",
        ]);
        assert_eq!(value(&flags, "page"), Some("3"));
        assert_eq!(value(&flags, "night"), Some(""));
        assert_eq!(value(&flags, "find"), None);
        assert_eq!(number(&flags, "page"), Some(3.0));
        assert_eq!(number(&flags, "zoom"), None);
        assert_eq!(number(&flags, "night"), None);
        assert!(has(&flags, "night") && !has(&flags, "present"));
        assert_eq!(
            fills(&flags),
            vec![
                ("name".into(), "Ada".into()),
                ("agree".into(), "Yes".into())
            ]
        );
    }
}
