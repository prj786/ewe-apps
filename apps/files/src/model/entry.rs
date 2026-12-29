//! A row of the pane: the back end's `fs::Entry` with its kind and display name
//! worked out once, plus the sort and filter of `@ewe/shared`'s `files.ts`.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use ewe_files_core::fs::Entry;
use ewe_files_core::trash::TrashEntry;

use super::kind::{FileKind, Sort};
use crate::services::icons::{self, Names};

/// One row as the pane shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The file name on disk.
    pub name: String,
    /// What the row is called: an eep card's app name, else the file name.
    pub display: String,
    pub path: PathBuf,
    pub dir: bool,
    pub link: bool,
    pub broken_link: bool,
    pub size: u64,
    /// ms since the epoch.
    pub mtime: i64,
    pub hidden: bool,
    pub mode: u32,
    pub kind: FileKind,
    /// The row is an eep card (or an installed app's folder): an app.
    pub app: Option<ewe_app_core::eep::AppCard>,
    /// A row of the Trash: where it came from and when it went.
    pub trashed: Option<Trashed>,
}

/// Where a trashed row came from (the Trash view's Original location and
/// Deleted columns).
#[derive(Debug, Clone, PartialEq)]
pub struct Trashed {
    pub original: PathBuf,
    /// ms since the epoch.
    pub deleted: i64,
}

impl Row {
    pub fn from_entry(e: Entry) -> Row {
        let kind = if e.dir {
            FileKind::Folder
        } else if e.app.is_some() {
            FileKind::App
        } else {
            FileKind::of_name(&e.name)
        };
        let display = e
            .app
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| e.name.clone());
        Row {
            display,
            path: PathBuf::from(&e.path),
            dir: e.dir,
            link: e.kind == "link",
            broken_link: e.target.as_deref() == Some("broken"),
            size: e.size,
            mtime: e.mtime,
            hidden: e.hidden,
            mode: e.mode,
            kind,
            app: e.app,
            name: e.name,
            trashed: None,
        }
    }

    /// A row of the Trash view (`trash::list`).
    pub fn from_trash(t: TrashEntry) -> Row {
        let kind = if t.dir {
            FileKind::Folder
        } else if t.app.is_some() {
            FileKind::App
        } else {
            FileKind::of_name(&t.name)
        };
        let display = t
            .app
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| t.name.clone());
        Row {
            display,
            path: PathBuf::from(&t.path),
            dir: t.dir,
            link: false,
            broken_link: false,
            size: t.size,
            mtime: t.mtime,
            hidden: false,
            mode: t.mode,
            kind,
            app: t.app,
            name: t.name,
            trashed: Some(Trashed {
                original: PathBuf::from(t.original),
                deleted: t.deleted,
            }),
        }
    }

    /// A row for tests and demos.
    pub fn demo(path: &str, dir: bool, size: u64, mtime: i64) -> Row {
        let name = Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let kind = if dir {
            FileKind::Folder
        } else {
            FileKind::of_name(&name)
        };
        Row {
            display: name.clone(),
            name,
            path: PathBuf::from(path),
            dir,
            link: false,
            broken_link: false,
            size,
            mtime,
            hidden: false,
            mode: if dir { 0o755 } else { 0o644 },
            kind,
            app: None,
            trashed: None,
        }
    }

    /// Executable, and not a package (`isExecutable` + the `exec` class).
    pub fn is_executable(&self) -> bool {
        !self.dir && self.mode & 0o111 != 0 && self.kind != FileKind::Package
    }

    /// The picture of the row in the icon theme; without one, [`Row::icon`].
    pub fn theme_icon(&self) -> Names {
        if self.dir {
            Names(icons::folder(&self.path), "folder")
        } else {
            self.kind.theme_icon(&self.name, self.is_executable())
        }
    }

    /// The icon the row draws (`terminal` for an executable of no known kind).
    pub fn icon(&self) -> &'static str {
        if self.is_executable() && self.kind == FileKind::Other {
            "terminal"
        } else {
            self.kind.icon()
        }
    }
}

/// `Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })`, near
/// enough: case-insensitive, runs of digits compared by value.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(char::is_ascii_digit) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(char::is_ascii_digit) {
                    nb.push(c);
                    bi.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let o = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                let (lx, ly) = (
                    x.to_lowercase().collect::<String>(),
                    y.to_lowercase().collect::<String>(),
                );
                let o = lx.cmp(&ly);
                if o != Ordering::Equal {
                    return o;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

/// `sortEntries`: folders first, then by the key, ties by name; `desc` flips
/// the order inside each group.
pub fn sort_rows(rows: &mut [Row], key: Sort, desc: bool) {
    rows.sort_by(|a, b| {
        if a.dir != b.dir {
            return if a.dir {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let order = match key {
            Sort::Name => Ordering::Equal,
            Sort::Mtime => a.mtime.cmp(&b.mtime),
            Sort::Size => {
                if a.dir {
                    Ordering::Equal
                } else {
                    a.size.cmp(&b.size)
                }
            }
            Sort::Kind => natural_cmp(a.kind.sort_name(), b.kind.sort_name()),
        };
        let order = if order == Ordering::Equal {
            natural_cmp(&a.display, &b.display)
        } else {
            order
        };
        if desc { order.reverse() } else { order }
    });
}

/// `filterEntries`: rows whose display name contains the query, case-insensitively.
pub fn filter_rows<'a>(rows: impl Iterator<Item = &'a Row>, query: &str) -> Vec<Row> {
    let q = query.trim().to_lowercase();
    rows.filter(|r| q.is_empty() || r.display.to_lowercase().contains(&q))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_first_then_natural_names() {
        let mut rows = vec![
            Row::demo("/h/b.txt", false, 1, 0),
            Row::demo("/h/Pictures", true, 0, 0),
            Row::demo("/h/a10.txt", false, 1, 0),
            Row::demo("/h/a2.txt", false, 1, 0),
            Row::demo("/h/Desktop", true, 0, 0),
        ];
        sort_rows(&mut rows, Sort::Name, false);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Desktop", "Pictures", "a2.txt", "a10.txt", "b.txt"]);
        sort_rows(&mut rows, Sort::Name, true);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Pictures", "Desktop", "b.txt", "a10.txt", "a2.txt"]);
    }

    #[test]
    fn size_sort_keeps_folders_by_name() {
        let mut rows = vec![
            Row::demo("/h/big", false, 100, 0),
            Row::demo("/h/small", false, 1, 0),
            Row::demo("/h/Z", true, 0, 0),
            Row::demo("/h/A", true, 0, 0),
        ];
        sort_rows(&mut rows, Sort::Size, false);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["A", "Z", "small", "big"]);
    }

    #[test]
    fn filter_is_case_insensitive_on_the_display_name() {
        let rows = [
            Row::demo("/h/README.md", false, 1, 0),
            Row::demo("/h/notes.txt", false, 1, 0),
        ];
        let found = filter_rows(rows.iter(), "read");
        assert_eq!(found.len(), 1);
        assert_eq!(filter_rows(rows.iter(), "  ").len(), 2);
    }
}
