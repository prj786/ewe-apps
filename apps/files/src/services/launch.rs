//! Launch arguments → what a window opens (`applyLaunch` in the old App.tsx).
//! Paths that are folders become tabs; a file opens its folder with the file
//! selected; `--select=<path>` selects that; `--folders` says every path is a
//! folder; `--tab` (a second launch) asks for a tab in the focused window instead
//! of a window; `--shot=<scene>` and `--shot-width=` / `--shot-height=` are for
//! `scripts/shot.sh`.

use std::path::{Path, PathBuf};

use ewe::app::Args;

/// One tab to open: a folder, and the files to select in it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Open {
    pub folder: PathBuf,
    pub select: Vec<PathBuf>,
}

/// What a launch asks for.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Launch {
    /// The tabs, in order (empty: the home folder).
    pub opens: Vec<Open>,
    /// `--tab`: in the focused window, not a new one.
    pub tab: bool,
    /// `--shot=<scene>`.
    pub shot: Option<String>,
    /// `--shot-width=` / `--shot-height=`: the root's size inside the window.
    pub shot_size: (Option<f32>, Option<f32>),
    /// Files given as plain arguments (no `--select=`, no `--open-with=`): the
    /// launch opens them as a click would (`applyLaunch`: an archive's card, a
    /// card's Install view, else the default app).
    pub bare: Vec<PathBuf>,
    /// `--properties`, `--open-with=`, `--install=`: phase 2 answers these.
    pub properties: bool,
    pub open_with: Option<PathBuf>,
    pub install: Option<PathBuf>,
}

impl Launch {
    /// Read `args`; `is_dir` says which paths are folders (`std::fs` in the app,
    /// anything in tests).
    pub fn parse(args: &Args, home: &Path, is_dir: impl Fn(&Path) -> bool) -> Launch {
        let folders = args.has("--folders");
        let mut paths = args.paths();
        let select_mode = args.value("--select").is_some_and(|s| !s.is_empty());
        if let Some(sel) = args.value("--select").filter(|s| !s.is_empty()) {
            paths.push(PathBuf::from(sel));
        }
        let open_with = args
            .value("--open-with")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let mut opens: Vec<Open> = Vec::new();
        let mut bare: Vec<PathBuf> = Vec::new();
        for p in paths {
            let dir = folders || is_dir(&p);
            if !dir && !select_mode && open_with.is_none() {
                bare.push(p.clone());
            }
            if dir {
                opens.push(Open {
                    folder: p,
                    select: Vec::new(),
                });
            } else {
                let folder = p
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from("/"));
                match opens.iter_mut().find(|o| o.folder == folder) {
                    Some(o) => o.select.push(p),
                    None => opens.push(Open {
                        folder,
                        select: vec![p],
                    }),
                }
            }
        }
        // `--open-with=<file>` alone opens the file's folder behind the dialog
        if opens.is_empty()
            && let Some(p) = &open_with
        {
            let folder = p
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("/"));
            opens.push(Open {
                folder,
                select: Vec::new(),
            });
        }
        if opens.is_empty() && args.value("--install").is_none() {
            opens.push(Open {
                folder: home.to_path_buf(),
                select: Vec::new(),
            });
        }
        let num = |flag: &str| {
            args.value(flag)
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| *v > 0.0)
        };
        Launch {
            opens,
            bare,
            tab: args.has("--tab"),
            shot: args.value("--shot").map(String::from),
            shot_size: (num("--shot-width"), num("--shot-height")),
            properties: args.has("--properties"),
            open_with,
            install: args
                .value("--install")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &[&str]) -> Args {
        Args::parse(
            raw.iter().map(|s| s.to_string()).collect(),
            PathBuf::from("/cwd"),
        )
    }

    #[test]
    fn folders_become_tabs_and_files_their_folder() {
        let home = Path::new("/home/me");
        let l = Launch::parse(
            &args(&["/home/me/Documents", "/home/me/a.txt", "/home/me/b.txt"]),
            home,
            |p| p.ends_with("Documents"),
        );
        assert_eq!(l.opens.len(), 2);
        assert_eq!(l.opens[0].folder, PathBuf::from("/home/me/Documents"));
        assert_eq!(l.opens[1].folder, PathBuf::from("/home/me"));
        assert_eq!(
            l.opens[1].select,
            vec![
                PathBuf::from("/home/me/a.txt"),
                PathBuf::from("/home/me/b.txt")
            ]
        );
        let l = Launch::parse(&args(&[]), home, |_| false);
        assert_eq!(
            l.opens,
            vec![Open {
                folder: home.to_path_buf(),
                select: vec![]
            }]
        );
    }

    #[test]
    fn select_tab_and_shot_flags() {
        let home = Path::new("/home/me");
        let l = Launch::parse(
            &args(&[
                "--select=/home/me/x.png",
                "--tab",
                "--shot=list",
                "--shot-width=700",
                "--folders",
            ]),
            home,
            |_| false,
        );
        // --folders says every path is a folder, --select's too (as the old app)
        assert_eq!(l.opens[0].folder, PathBuf::from("/home/me/x.png"));
        assert!(l.tab);
        assert_eq!(l.shot.as_deref(), Some("list"));
        assert_eq!(l.shot_size, (Some(700.0), None));
        let l = Launch::parse(&args(&["--select=/home/me/x.png"]), home, |_| false);
        assert_eq!(l.opens[0].select, vec![PathBuf::from("/home/me/x.png")]);
        let l = Launch::parse(&args(&["--open-with=/home/me/x.png"]), home, |_| false);
        assert_eq!(l.opens[0].folder, PathBuf::from("/home/me"));
        assert_eq!(l.open_with, Some(PathBuf::from("/home/me/x.png")));
    }

    /// What `packaging/ewe-files-app.desktop` (`Exec=ewe-files-app %U`) and
    /// eep's card handler hand over.
    #[test]
    fn desktop_entry_and_eep_launches() {
        let home = Path::new("/home/me");
        // %U: file URIs, percent-decoded; a folder is a tab, a file is a bare
        // file (opened as a click would) selected in its folder
        let l = Launch::parse(
            &args(&[
                "file:///home/me/My%20Documents",
                "file:///home/me/a%20b.tar.gz",
            ]),
            home,
            |p| p.ends_with("My Documents"),
        );
        assert_eq!(l.opens[0].folder, PathBuf::from("/home/me/My Documents"));
        assert_eq!(
            l.opens[1].select,
            vec![PathBuf::from("/home/me/a b.tar.gz")]
        );
        assert_eq!(l.bare, vec![PathBuf::from("/home/me/a b.tar.gz")]);
        // %F / a terminal: relative paths join the launch's working directory
        let l = Launch::parse(&args(&["Downloads"]), home, |_| true);
        assert_eq!(l.opens[0].folder, PathBuf::from("/cwd/Downloads"));
        // other schemes (trash:///, sftp://) are not paths: Home, as 0.7.0 did
        let l = Launch::parse(&args(&["trash:///"]), home, |_| true);
        assert_eq!(l.opens[0].folder, home.to_path_buf());
        assert!(l.bare.is_empty());
        // `eep open --ask` → `ewe-files-app --install=<card>`: no folder window
        let l = Launch::parse(&args(&["--install=/home/me/Blender.eep"]), home, |_| false);
        assert!(l.opens.is_empty());
        assert_eq!(l.install, Some(PathBuf::from("/home/me/Blender.eep")));
    }
}
