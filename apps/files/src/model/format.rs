//! Words from numbers and paths: `formatBytes`, the list's dates, crumbs,
//! `~` paths — the same output as `@ewe/shared`'s `format.ts` / `files-app.ts`.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, TimeZone};

/// `formatBytes`: decimal units, one decimal under 100.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes == 0 {
        return "0 B".into();
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 || value >= 100.0 {
        format!("{} {}", value.round(), UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The time of day as `Intl.DateTimeFormat(undefined, { timeStyle: 'short' })`
/// writes it in en-US: "6:44 PM".
pub fn clock_time(t: &DateTime<Local>) -> String {
    t.format("%-I:%M %p").to_string()
}

/// `dateStyle: 'medium'` in en-US: "Nov 30, 2026".
pub fn medium_date(t: &DateTime<Local>) -> String {
    t.format("%b %-d, %Y").to_string()
}

/// The list's Modified column (`formatDate` in pane.tsx): "Today 6:44 PM" for
/// today, else the medium date; "" for 0.
pub fn format_date(ms: i64) -> String {
    format_date_at(ms, Local::now())
}

pub fn format_date_at(ms: i64, now: DateTime<Local>) -> String {
    if ms == 0 {
        return String::new();
    }
    let Some(t) = Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    if t.date_naive() == now.date_naive() {
        format!("{} {}", ewe::tr!("files-today"), clock_time(&t))
    } else {
        medium_date(&t)
    }
}

/// `dateStyle: 'medium', timeStyle: 'short'`: "Dec 5, 2026, 6:44 PM".
pub fn format_date_time(ms: i64) -> String {
    match Local.timestamp_millis_opt(ms).single() {
        Some(t) => format!("{}, {}", medium_date(&t), clock_time(&t)),
        None => String::new(),
    }
}

/// `baseName`: "/" for the root.
pub fn base_name(path: &Path) -> String {
    match path.file_name() {
        Some(n) => n.to_string_lossy().into_owned(),
        None => "/".into(),
    }
}

/// `tildePath`: the home folder as `~`.
pub fn tilde_path(path: &Path, home: &Path) -> String {
    if home == Path::new("/") || home.as_os_str().is_empty() {
        return path.to_string_lossy().into_owned();
    }
    if path == home {
        return "~".into();
    }
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.to_string_lossy()),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

/// A folder that reads as a place of its own (`PathRoot`): the first crumb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathRoot {
    pub label: String,
    pub path: PathBuf,
}

/// One crumb of the path field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub path: PathBuf,
}

/// `pathCrumbs`: the deepest root that holds the path (Home, a mounted device),
/// "/" when none, then every folder below.
pub fn path_crumbs(path: &Path, home: &Path, roots: &[PathRoot]) -> Vec<Crumb> {
    let mut first = PathRoot {
        label: "/".into(),
        path: PathBuf::from("/"),
    };
    let mut candidates: Vec<PathRoot> = Vec::new();
    if !home.as_os_str().is_empty() {
        candidates.push(PathRoot {
            label: ewe::tr!("files-home"),
            path: home.to_path_buf(),
        });
    }
    candidates.extend(roots.iter().cloned());
    for r in candidates {
        if !r.path.as_os_str().is_empty()
            && path.starts_with(&r.path)
            && r.path.as_os_str().len() > first.path.as_os_str().len()
        {
            first = r;
        }
    }
    let mut out = vec![Crumb {
        label: first.label.clone(),
        path: first.path.clone(),
    }];
    let mut acc = first.path.clone();
    if let Ok(rest) = path.strip_prefix(&first.path) {
        for part in rest.components() {
            let name = part.as_os_str().to_string_lossy().into_owned();
            if name.is_empty() || name == "/" {
                continue;
            }
            acc = acc.join(&name);
            out.push(Crumb {
                label: name,
                path: acc.clone(),
            });
        }
    }
    out
}

/// `${n} ${one}` with an "s" for more than one (the status line's counts).
pub fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("{n} {one}")
    } else {
        format!("{n} {one}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_read_like_the_old_app() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(19), "19 B");
        assert_eq!(format_bytes(376), "376 B");
        assert_eq!(format_bytes(26_600), "26.6 KB");
        assert_eq!(format_bytes(1_468_006_400), "1.5 GB");
        assert_eq!(format_bytes(14_800_000_000), "14.8 GB");
        assert_eq!(format_bytes(123_456_789), "123 MB");
    }

    #[test]
    fn crumbs_start_at_the_deepest_root() {
        crate::i18n();
        let home = Path::new("/home/me");
        let c = path_crumbs(Path::new("/home/me/Documents/Taxes"), home, &[]);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Home", "Documents", "Taxes"]);
        assert_eq!(c[2].path, PathBuf::from("/home/me/Documents/Taxes"));
        let c = path_crumbs(Path::new("/etc/fonts"), home, &[]);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["/", "etc", "fonts"]);
        let roots = [PathRoot {
            label: "Pixel".into(),
            path: PathBuf::from("/run/user/1000/x"),
        }];
        let c = path_crumbs(Path::new("/run/user/1000/x/DCIM"), home, &roots);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Pixel", "DCIM"]);
    }

    #[test]
    fn tilde_and_base_names() {
        let home = Path::new("/home/me");
        assert_eq!(tilde_path(Path::new("/home/me"), home), "~");
        assert_eq!(tilde_path(Path::new("/home/me/a"), home), "~/a");
        assert_eq!(tilde_path(Path::new("/etc"), home), "/etc");
        assert_eq!(base_name(Path::new("/")), "/");
        assert_eq!(base_name(Path::new("/a/b.txt")), "b.txt");
        assert_eq!(plural(1, "file"), "1 file");
        assert_eq!(plural(6, "file"), "6 files");
    }

    #[test]
    fn dates_say_today_or_the_medium_date() {
        crate::i18n();
        let now = Local.with_ymd_and_hms(2026, 12, 5, 18, 44, 0).unwrap();
        assert_eq!(format_date_at(now.timestamp_millis(), now), "Today 6:44 PM");
        let then = Local.with_ymd_and_hms(2026, 11, 30, 10, 12, 0).unwrap();
        assert_eq!(format_date_at(then.timestamp_millis(), now), "Nov 30, 2026");
        assert_eq!(format_date_at(0, now), "");
    }
}
