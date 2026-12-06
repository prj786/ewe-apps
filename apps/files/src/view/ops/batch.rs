//! Rename many: the rule and the names it makes (`batchRenameNames` and
//! `isFileName` of `@ewe/shared`), and the little name helpers of `files-app.ts`
//! (`uniqueName`, `cardFileName`, `cardStem`, `isInstallRequest`).

/// How the case of each name changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Case {
    #[default]
    Keep,
    Lower,
    Upper,
    Title,
}

/// The rule of the Rename many dialog (`BatchRename`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub find: String,
    pub replace: String,
    /// `{n}` numbering: the first number and how many digits; 0 digits = off.
    pub number_start: u32,
    pub number_digits: u8,
    /// The Start at field as typed (the number follows it).
    pub start_text: String,
    pub prefix: String,
    pub suffix: String,
    pub case: Case,
}

impl Default for Rule {
    /// `DEFAULT_BATCH_RENAME`.
    fn default() -> Rule {
        Rule {
            find: String::new(),
            replace: String::new(),
            number_start: 1,
            number_digits: 0,
            start_text: "1".into(),
            prefix: String::new(),
            suffix: String::new(),
            case: Case::Keep,
        }
    }
}

/// `splitName`: a folder keeps its whole name; a file's extension is the part
/// after its last dot (a leading dot is no extension).
fn split_name(name: &str, dir: bool) -> (&str, &str) {
    if dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// `toLowerCase()` then an upper-case letter at the start and after a space,
/// `_` or `-`.
fn title_case(stem: &str) -> String {
    let mut out = String::with_capacity(stem.len());
    let mut at_start = true;
    for c in stem.to_lowercase().chars() {
        if at_start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        at_start = c.is_whitespace() || c == '_' || c == '-';
    }
    out
}

/// The new names for `entries` (`(name, dir)`, in order); extensions stay.
pub fn names(entries: &[(String, bool)], rule: &Rule) -> Vec<String> {
    entries
        .iter()
        .enumerate()
        .map(|(i, (name, dir))| {
            let (stem0, ext) = split_name(name, *dir);
            let mut stem = stem0.to_string();
            if !rule.find.is_empty() {
                stem = stem.replace(&rule.find, &rule.replace);
            }
            stem = match rule.case {
                Case::Keep => stem,
                Case::Lower => stem.to_lowercase(),
                Case::Upper => stem.to_uppercase(),
                Case::Title => title_case(&stem),
            };
            if rule.number_digits > 0 {
                let n = format!(
                    "{:0width$}",
                    u64::from(rule.number_start) + i as u64,
                    width = usize::from(rule.number_digits)
                );
                stem = if stem.contains("{n}") {
                    stem.replace("{n}", &n)
                } else {
                    format!("{stem} {n}")
                };
            }
            format!("{}{stem}{}{ext}", rule.prefix, rule.suffix)
        })
        .collect()
}

/// `isFileName`: a name a file can have.
pub fn is_file_name(name: &str) -> bool {
    ewe_files_core::fs::valid_name(name)
}

/// How many of `names` clash with each other or are not allowed.
pub fn problems(names: &[String]) -> usize {
    let mut seen = std::collections::HashSet::new();
    names
        .iter()
        .filter(|n| !is_file_name(n) || !seen.insert(n.as_str()))
        .count()
}

/// `uniqueName`: `base`, else `base 2`, `base 3`… among `taken`.
pub fn unique_name<'a>(taken: impl IntoIterator<Item = &'a str>, base: &str) -> String {
    let names: std::collections::HashSet<&str> = taken.into_iter().collect();
    if !names.contains(base) {
        return base.to_string();
    }
    (2..1000)
        .map(|n| format!("{base} {n}"))
        .find(|n| !names.contains(n.as_str()))
        .unwrap_or_else(|| format!("{base} {}", chrono::Utc::now().timestamp_millis()))
}

/// `cardFileName`: a renamed eep card keeps its `.eep` whatever was typed.
pub fn card_file_name(typed: &str) -> String {
    let name = typed.trim();
    if name.to_lowercase().ends_with(".eep") {
        name.to_string()
    } else {
        format!("{name}.eep")
    }
}

/// `cardStem`: the card's file name without `.eep` (its rename field).
pub fn card_stem(file_name: &str) -> &str {
    if file_name.to_lowercase().ends_with(".eep") {
        &file_name[..file_name.len() - 4]
    } else {
        file_name
    }
}

/// `isInstallRequest`: a card or an AppImage, which asks eep for an app when
/// it lands in Applications.
pub fn is_install_request(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".eep") || n.ends_with(".appimage")
}

/// An eep card file (`/\.eep$/i`).
pub fn is_card(name: &str) -> bool {
    name.to_lowercase().ends_with(".eep")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<(String, bool)> {
        vec![
            ("IMG_001.jpg".into(), false),
            ("IMG_002.jpg".into(), false),
            ("Holiday".into(), true),
        ]
    }

    #[test]
    fn finds_and_replaces_and_keeps_extensions() {
        let rule = Rule {
            find: "IMG_".into(),
            replace: "Rome ".into(),
            ..Rule::default()
        };
        assert_eq!(
            names(&files(), &rule),
            ["Rome 001.jpg", "Rome 002.jpg", "Holiday"]
        );
    }

    #[test]
    fn numbers_prefixes_suffixes_and_case() {
        let rule = Rule {
            number_start: 5,
            number_digits: 2,
            prefix: "x-".into(),
            suffix: "-y".into(),
            case: Case::Lower,
            ..Rule::default()
        };
        assert_eq!(
            names(&files(), &rule),
            ["x-img_001 05-y.jpg", "x-img_002 06-y.jpg", "x-holiday 07-y"]
        );
        let rule = Rule {
            number_digits: 3,
            ..Rule::default()
        };
        assert_eq!(
            names(&[("photo {n}.png".into(), false)], &rule),
            ["photo 001.png"]
        );
        let rule = Rule {
            case: Case::Title,
            ..Rule::default()
        };
        assert_eq!(
            names(&[("my summer-trip_photos.jpg".into(), false)], &rule),
            ["My Summer-Trip_Photos.jpg"]
        );
    }

    #[test]
    fn clashes_and_bad_names_are_problems() {
        assert_eq!(problems(&["a".into(), "b".into()]), 0);
        assert_eq!(problems(&["a".into(), "a".into()]), 1);
        assert_eq!(problems(&["a/b".into(), "".into(), "..".into()]), 3);
    }

    #[test]
    fn unique_names_count_from_two() {
        assert_eq!(unique_name(["a", "b"], "New folder"), "New folder");
        assert_eq!(
            unique_name(["New folder", "New folder 2"], "New folder"),
            "New folder 3"
        );
    }

    #[test]
    fn cards_keep_their_extension() {
        assert_eq!(card_file_name(" GIMP "), "GIMP.eep");
        assert_eq!(card_file_name("GIMP.EEP"), "GIMP.EEP");
        assert_eq!(card_stem("GIMP.eep"), "GIMP");
        assert_eq!(card_stem("notes.txt"), "notes.txt");
        assert!(is_install_request("Tool.AppImage"));
        assert!(is_install_request("gimp.eep"));
        assert!(!is_install_request("a.zip"));
    }
}
