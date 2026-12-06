//! eep's side of ewe Files (`eep/docs/CARD.md`): what eep is installing right now (its
//! activity file, followed), what a card is before its app is installed (`eep card`),
//! Install (`eep add`: the card goes into Applications and its app is fetched), Make an
//! app (`eep add <archive>`, eep 0.6: the app in an archive becomes an installed app)
//! and Remove (`eep remove`: an installed app's folder is root's, eep takes it out —
//! with its links and the libraries nothing else needs — after an administrator's
//! password). Starting an app is [`crate::misc::eep_open`].

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, SystemTime};

use ewe_app_core::eep::{self, Activity, AppCard};
use notify::{RecursiveMode, Watcher};
use serde::Serialize;

use crate::ops::Emit;

/// While something is in flight the file is read again this often even when it did
/// not change: an eep that was killed says nothing more, and its entry has to go.
const LIVENESS: Duration = Duration::from_secs(3);

/// What eep is installing right now.
pub fn activity() -> Vec<Activity> {
    eep::read_activity(&eep::activity_file())
}

/// Follow eep's activity file: `eep-activity [entries]` whenever what it says changes.
pub fn watch_activity(emit: Emit) {
    watch_activity_at(eep::activity_file(), emit);
}

fn watch_activity_at(file: PathBuf, emit: Emit) {
    std::thread::spawn(move || {
        let Some(dir) = file.parent().map(Path::to_path_buf) else {
            return;
        };
        // eep makes the folder when it first installs something; a watch needs it now
        let _ = std::fs::create_dir_all(&dir);
        let (tx, rx) = mpsc::channel::<()>();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            // notify reports reads too (OPEN): only changes count
            if let Ok(e) = res
                && !matches!(e.kind, notify::EventKind::Access(_))
            {
                let _ = tx.send(());
            }
        });
        // No watch (out of inotify watches): look every few seconds instead — an
        // install must never show as stuck because nobody is told.
        let mut watcher = watcher.ok();
        let watching = watcher
            .as_mut()
            .is_some_and(|w| w.watch(&dir, RecursiveMode::NonRecursive).is_ok());
        let mut last = eep::read_activity(&file);
        loop {
            if !watching {
                std::thread::sleep(LIVENESS);
            } else if last.is_empty() {
                if rx.recv().is_err() {
                    return;
                }
            } else if matches!(
                rx.recv_timeout(LIVENESS),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ) {
                return;
            }
            // one write by eep is several events (a temp file, then a rename)
            while rx.try_recv().is_ok() {}
            let now = eep::read_activity(&file);
            if now != last {
                emit("eep-activity", serde_json::json!(now));
                last = now;
            }
        }
    });
}

/// What the Install view shows of a card: the app as a row has it, and what eep says
/// about it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardInfo {
    pub path: String,
    /// for the icon's URL (`/app-icon?m=`)
    pub mtime: i64,
    pub app: AppCard,
    /// eep's `eep card <file>`: `installed` (the card that holds this app in
    /// Applications), `ready`, `download` (bytes an install would fetch now)…; null
    /// without eep, or when eep does not take the card
    pub info: Option<serde_json::Value>,
}

pub fn card_info(path: &Path) -> Result<CardInfo, String> {
    let entry = crate::fs::entry_for(path).ok_or("It no longer exists")?;
    let app = entry.app.ok_or("This file is not an app")?;
    let info = crate::places::tool_path("eep").and_then(|eep| card_json(&eep, path));
    Ok(CardInfo {
        path: entry.path,
        mtime: entry.mtime,
        app,
        info,
    })
}

fn card_json(eep: &Path, card: &Path) -> Option<serde_json::Value> {
    let out = Command::new(eep)
        .arg("card")
        .arg(card)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    serde_json::from_slice::<serde_json::Value>(&out.stdout)
        .ok()
        .filter(|v| v["ok"] == true)
}

/// What `eep add` answered when it was done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub ok: bool,
    /// why not, in short words
    pub error: Option<String>,
    /// the app's card in Applications
    pub card: Option<String>,
    pub app_id: Option<String>,
    /// the app's name as eep says it (an archive's app: the archive's name is not it)
    pub name: Option<String>,
    /// an archive with more than one program: the ones eep could start (paths inside
    /// the archive). The page asks which, and adds again with `--program`.
    pub choose: Vec<String>,
    /// missing libraries: the Arch packages that bring them (eep's `error` names them)
    pub packages: Vec<String>,
    /// the archive went to the Trash once its app was made
    pub trashed: bool,
    /// the person closed the password dialog: nothing to tell them
    pub declined: bool,
}

/// eep's one line → [`Added`]. No JSON at all is a failure too (eep was killed).
pub fn added(line: &str) -> Added {
    let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap_or_default();
    let text = |key: &str| v[key].as_str().map(str::to_string);
    let texts = |key: &str| -> Vec<String> {
        v[key]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|x| x.as_str())
                    .filter(|x| !x.trim().is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let ok = v["ok"] == true;
    let error = (!ok).then(|| {
        crate::misc::eep_error(line).unwrap_or_else(|| "The install did not finish".into())
    });
    Added {
        ok,
        declined: error.as_deref().is_some_and(|e| e.contains(DECLINED)),
        error,
        card: text("card"),
        app_id: text("id"),
        name: text("name").filter(|n| !n.trim().is_empty()),
        choose: if ok { Vec::new() } else { texts("choose") },
        packages: if ok { Vec::new() } else { texts("packages") },
        trashed: ok && v["trashed"] == true,
    }
}

/// `eep add <card>` (eep/docs/CARD.md): the card goes into Applications when it is
/// elsewhere, and its app is installed — not started; for an app that lives in
/// `/Applications` eep asks for an administrator's password on the way. `done` gets
/// eep's answer when the install ends; how far it is comes through the activity file
/// meanwhile.
///
/// The same for an archive (eep 0.6, "Make an app"): eep finds the app inside and
/// installs it. `program` is the one the person chose when eep found several
/// (`--program <path>`, one of eep's `choose`).
pub fn add(
    path: &Path,
    program: Option<&str>,
    done: impl FnOnce(Added) + Send + 'static,
) -> Result<(), String> {
    if !path.is_file() {
        return Err("It no longer exists".into());
    }
    let eep = crate::places::tool_path("eep").ok_or("eep is not installed")?;
    add_with(&eep, &add_args(path, program)?, done)
}

/// What follows `eep add`, each its own argument: the file, and `--program <path>`
/// when one was chosen. A program eep could read as an option is refused.
fn add_args(path: &Path, program: Option<&str>) -> Result<Vec<OsString>, String> {
    let mut args = vec![path.as_os_str().to_owned()];
    if let Some(p) = program {
        if p.trim().is_empty() || p.starts_with('-') {
            return Err("Not a program in the archive".into());
        }
        args.push("--program".into());
        args.push(p.into());
    }
    Ok(args)
}

/// A small `sh` in its own session hands us eep's line: the install goes on when the
/// window (or Files) closes, and eep never writes its answer into a dead pipe. One
/// line is all eep ever prints on stdout (its rule: one JSON object, exit 0; Nix's
/// progress goes to stderr). eep's arguments reach it as they are (`"$@"`), never
/// pasted into the script.
const EEP_ADD_SH: &str =
    r#""$0" add "$@" | { trap '' PIPE; IFS= read -r line; printf '%s\n' "$line"; }"#;

fn add_with(
    eep: &Path,
    args: &[OsString],
    done: impl FnOnce(Added) + Send + 'static,
) -> Result<(), String> {
    let mut c = Command::new("sh");
    c.arg("-c")
        .arg(EEP_ADD_SH)
        .arg(eep)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    unsafe {
        use std::os::unix::process::CommandExt;
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    let out = child.stdout.take();
    // never on the UI: the line comes when the download is done
    std::thread::spawn(move || {
        let mut line = String::new();
        if let Some(out) = out {
            use std::io::{BufRead, Read};
            let _ = std::io::BufReader::new(out.take(64 * 1024)).read_line(&mut line);
        }
        done(added(&line));
        let _ = child.wait();
    });
    Ok(())
}

/// eep's words when the person closed the password dialog (its helper's `Declined`):
/// they said no, there is nothing to tell them.
const DECLINED: &str = "the password dialog was closed";

/// The first eep that makes an app of an archive (`eep add <archive>`).
const ARCHIVES_SINCE: (u64, u64, u64) = (0, 6, 0);

/// Whether this eep makes an app of an archive ("Make an app"): its `eep --version` is
/// [`ARCHIVES_SINCE`] or later. Asked once per eep binary — its path, size and date:
/// an eep updated while Files runs is asked again, another window is not.
pub fn takes_archives(eep: &Path) -> bool {
    type Seen = Option<((PathBuf, u64, Option<SystemTime>), bool)>;
    static SEEN: Mutex<Seen> = Mutex::new(None);
    let Ok(meta) = std::fs::metadata(eep) else {
        return false;
    };
    let key = (eep.to_path_buf(), meta.len(), meta.modified().ok());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, yes)) = seen.as_ref()
        && *k == key
    {
        return *yes;
    }
    let yes = crate::places::run_at(eep, &["--version"], Duration::from_secs(2))
        .is_some_and(|out| version_takes_archives(&out));
    *seen = Some((key, yes));
    yes
}

fn version_takes_archives(out: &str) -> bool {
    version_numbers(out).is_some_and(|v| v >= ARCHIVES_SINCE)
}

/// The version `eep --version` prints ("eep 0.6.0-beta", or `{"version": "…"}`) as
/// numbers. A pre-release counts as its release: 0.6.0-beta is the eep that brought
/// archives (every eep so far is a beta).
fn version_numbers(out: &str) -> Option<(u64, u64, u64)> {
    let json = serde_json::from_str::<serde_json::Value>(out.trim()).ok();
    let word = match json.as_ref().and_then(|v| v["version"].as_str()) {
        Some(v) => v,
        None => out.split_whitespace().find(|w| {
            w.trim_start_matches('v')
                .starts_with(|c: char| c.is_ascii_digit())
        })?,
    };
    let release = word.trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = release.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |n| n.parse().ok())?;
    let patch = parts.next().map_or(Some(0), |n| n.parse().ok())?;
    Some((major, minor, patch))
}

/// An app eep did not remove, and why (pacman kept it, its folder could not go…).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Kept {
    pub id: String,
    pub why: String,
}

/// What `eep remove` answered.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    pub ok: bool,
    /// eep's words when nothing was removed
    pub error: Option<String>,
    /// the person closed the password dialog: nothing changed, and nothing is to be said
    pub declined: bool,
    /// the apps that are gone
    pub removed: Vec<String>,
    pub kept: Vec<Kept>,
}

/// eep's one line → [`Removed`]: one app answers as an object of its own, several
/// as `apps`; no JSON at all is a failure (eep was killed).
pub fn removed(line: &str) -> Removed {
    let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap_or_default();
    if v["ok"] != true {
        let error =
            crate::misc::eep_error(line).unwrap_or_else(|| "The app was not removed".into());
        return Removed {
            ok: false,
            declined: error.contains(DECLINED),
            error: Some(error),
            removed: Vec::new(),
            kept: Vec::new(),
        };
    }
    let apps = match v["apps"].as_array() {
        Some(list) => list.clone(),
        None => vec![v.clone()],
    };
    let (mut gone, mut kept) = (Vec::new(), Vec::new());
    for a in apps {
        let Some(id) = a["id"].as_str() else { continue };
        match (a["kept"].as_str(), a["removed"].as_bool()) {
            (Some(why), _) => kept.push(Kept {
                id: id.into(),
                why: why.into(),
            }),
            (None, Some(false)) => kept.push(Kept {
                id: id.into(),
                why: "eep did not remove it".into(),
            }),
            _ => gone.push(id.into()),
        }
    }
    Removed {
        ok: true,
        error: None,
        declined: false,
        removed: gone,
        kept,
    }
}

/// An app id as eep takes one (`a-z 0-9 -`, never a leading `-`): nothing else reaches
/// its command line.
fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `eep remove <id>…` (eep/docs/CARD.md): what Delete is for an installed app's folder.
/// eep asks for an administrator's password itself (polkit) and answers when it is
/// done, so this waits — never on the UI thread.
pub fn remove(ids: &[String]) -> Result<Removed, String> {
    let eep = crate::places::tool_path("eep").ok_or("eep is not installed")?;
    remove_with(&eep, ids)
}

fn remove_with(eep: &Path, ids: &[String]) -> Result<Removed, String> {
    if ids.is_empty() || !ids.iter().all(|id| plain_id(id)) {
        return Err("Not an app".into());
    }
    let out = Command::new(eep)
        .arg("remove")
        .args(ids)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(removed(
        text.lines().find(|l| !l.trim().is_empty()).unwrap_or(""),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn eeps_answer_to_remove() {
        // one app, its folder gone
        let one = removed(
            r#"{"ok":true,"id":"gimp","launchers":[],"shims":[],"icons":[],"roots":[],"card":"/Applications/GIMP.eep","bundle":true,"removed":true}"#,
        );
        assert!(one.ok && !one.declined && one.error.is_none());
        assert_eq!(one.removed, vec!["gimp".to_string()]);
        // several: one pacman kept
        let two = removed(
            r#"{"ok":true,"apps":[{"id":"gimp","bundle":true,"removed":true},{"id":"zen","bundle":true,"removed":false,"kept":"pacman: zen is needed by something"}]}"#,
        );
        assert_eq!(two.removed, vec!["gimp".to_string()]);
        assert_eq!(
            two.kept,
            vec![Kept {
                id: "zen".into(),
                why: "pacman: zen is needed by something".into()
            }]
        );
        // the person closed the password dialog: nothing to say
        let no = removed(
            r#"{"ok":false,"error":"it was not allowed (the password dialog was closed)"}"#,
        );
        assert!(!no.ok && no.declined && no.removed.is_empty());
        // any other no is said in eep's words
        let failed = removed(r#"{"ok":false,"error":"gimp is not an app in /Applications"}"#);
        assert!(!failed.ok && !failed.declined);
        assert_eq!(
            failed.error.as_deref(),
            Some("gimp is not an app in /Applications")
        );
        let killed = removed("");
        assert!(!killed.ok && !killed.declined && killed.error.is_some());
    }

    #[test]
    fn remove_hands_eep_the_ids_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let args = dir.path().join("args");
        let eep = fake_eep(
            dir.path(),
            &format!(
                r#"printf '%s\n' "$@" > '{}'; printf '{{"ok":true,"apps":[{{"id":"%s"}},{{"id":"%s"}}]}}\n' "$2" "$3""#,
                args.display()
            ),
        );
        let ids = vec!["gimp".to_string(), "zen-browser".to_string()];
        let got = remove_with(&eep, &ids).unwrap();
        assert_eq!(got.removed, ids);
        assert_eq!(
            std::fs::read_to_string(&args).unwrap(),
            "remove\ngimp\nzen-browser\n",
            "one `eep remove` for all of them"
        );
        for bad in ["", "-rf", "../gimp", "GIMP", "a b"] {
            assert!(remove_with(&eep, &[bad.to_string()]).is_err(), "{bad:?}");
        }
        assert!(remove_with(&eep, &[]).is_err());
    }

    #[test]
    fn eeps_answer_to_an_archive() {
        let made = added(
            r#"{"ok":true,"id":"antigravity","name":"Antigravity","version":"2.37.0","card":"/Applications/Antigravity.eep","bundle":true,"archive":"Antigravity.tar.gz","trashed":true}"#,
        );
        assert!(made.ok && made.error.is_none() && made.trashed);
        assert_eq!(made.name.as_deref(), Some("Antigravity"));
        assert_eq!(made.card.as_deref(), Some("/Applications/Antigravity.eep"));
        assert_eq!(made.app_id.as_deref(), Some("antigravity"));
        assert!(made.choose.is_empty() && made.packages.is_empty());
        // kept where it was
        let kept = added(r#"{"ok":true,"id":"x","name":"X","card":"/a","trashed":false}"#);
        assert!(kept.ok && !kept.trashed);
        // several programs: which one?
        let which = added(
            r#"{"ok":false,"error":"Foo has more than one program: which one starts it?","name":"Foo","choose":["bin/foo","bin/foo-cli",3,""]}"#,
        );
        assert!(!which.ok && !which.declined && !which.trashed);
        assert_eq!(
            which.choose,
            vec!["bin/foo".to_string(), "bin/foo-cli".into()]
        );
        assert_eq!(which.name.as_deref(), Some("Foo"));
        assert_eq!(
            which.error.as_deref(),
            Some("Foo has more than one program: which one starts it?")
        );
        // missing libraries
        let missing = added(
            r#"{"ok":false,"error":"Foo needs gtk3: install it first","name":"Foo","missing":["libgtk-3.so.0"],"packages":["gtk3"]}"#,
        );
        assert_eq!(missing.packages, vec!["gtk3".to_string()]);
        assert!(missing.choose.is_empty());
        assert_eq!(
            missing.error.as_deref(),
            Some("Foo needs gtk3: install it first")
        );
        // anything else is said in eep's words
        let none = added(r#"{"ok":false,"error":"No app inside photos.zip"}"#);
        assert!(none.name.is_none() && none.choose.is_empty() && none.packages.is_empty());
        assert_eq!(none.error.as_deref(), Some("No app inside photos.zip"));
        // the person closed the password dialog
        let no = added(
            r#"{"ok":false,"error":"it was not installed (the password dialog was closed)"}"#,
        );
        assert!(!no.ok && no.declined);
    }

    #[test]
    fn eep_takes_archives_from_0_6() {
        for (out, yes) in [
            ("eep 0.6.0-beta\n", true),
            ("eep 0.6.0\n", true),
            ("eep 0.6.1-beta", true),
            ("eep 0.10.0-beta", true),
            ("eep 1.0.0", true),
            ("eep v0.7.2", true),
            (r#"{"ok":true,"version":"0.6.0-beta"}"#, true),
            ("eep 0.5.0-beta\n", false),
            ("eep 0.5.9", false),
            ("eep 0.4.1-beta", false),
            (r#"{"ok":true,"version":"0.5.0-beta"}"#, false),
            ("eep", false),
            ("", false),
            ("eep x.y.z", false),
        ] {
            assert_eq!(version_takes_archives(out), yes, "{out:?}");
        }
        assert_eq!(version_numbers("eep 0.6.0-beta"), Some((0, 6, 0)));
        assert_eq!(version_numbers("eep 2"), Some((2, 0, 0)));
    }

    #[test]
    fn takes_archives_asks_eep_once_per_binary() {
        let dir = tempfile::tempdir().unwrap();
        let count = dir.path().join("count");
        let body = |version: &str| {
            format!(
                r#"[ "$1" = --version ] && echo x >> '{}' && echo 'eep {version}'"#,
                count.display()
            )
        };
        let eep = fake_eep(dir.path(), &body("0.6.0-beta"));
        assert!(takes_archives(&eep));
        assert!(takes_archives(&eep));
        let asked = || std::fs::read_to_string(&count).unwrap().lines().count();
        assert_eq!(asked(), 1, "asked once");
        // an older eep in its place (another size): asked again
        std::fs::write(
            &eep,
            format!("#!/bin/sh\n{}\n# older\n", body("0.5.0-beta")),
        )
        .unwrap();
        assert!(!takes_archives(&eep));
        assert_eq!(asked(), 2);
        assert!(!takes_archives(&dir.path().join("no-eep")));
    }

    #[test]
    fn make_an_app_hands_eep_the_archive_and_the_program() {
        let dir = tempfile::tempdir().unwrap();
        let args = dir.path().join("args");
        let eep = fake_eep(
            dir.path(),
            &format!(
                r#"printf '%s\n' "$@" > '{}'; printf '{{"ok":true,"id":"foo","name":"Foo","card":"/Applications/Foo.eep","trashed":true}}\n'"#,
                args.display()
            ),
        );
        // a name a shell would take apart
        let archive = dir.path().join("Foo $(echo no) 'x'.tar.gz");
        std::fs::write(&archive, b"").unwrap();
        let run = |program: Option<&str>| {
            let (tx, rx) = mpsc::channel();
            add_with(&eep, &add_args(&archive, program).unwrap(), move |r| {
                tx.send(r).unwrap()
            })
            .unwrap();
            let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            (got, std::fs::read_to_string(&args).unwrap())
        };
        let (got, argv) = run(None);
        assert!(got.ok && got.trashed);
        assert_eq!(got.name.as_deref(), Some("Foo"));
        assert_eq!(argv, format!("add\n{}\n", archive.display()));
        let (_, argv) = run(Some("bin/foo cli"));
        assert_eq!(
            argv,
            format!("add\n{}\n--program\nbin/foo cli\n", archive.display())
        );
        for bad in ["", " ", "-rf", "--program"] {
            assert!(add_args(&archive, Some(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn eeps_answer_to_add() {
        let ok = added(
            r#"{"ok":true,"id":"blender","name":"Blender","card":"/Applications/Blender.eep","moved":true}"#,
        );
        assert!(ok.ok && ok.error.is_none());
        assert_eq!(ok.app_id.as_deref(), Some("blender"));
        assert_eq!(ok.card.as_deref(), Some("/Applications/Blender.eep"));
        let failed = added(
            r#"{"ok":false,"error":"No connection to the app server. Check the internet and try again.","id":"blender","card":"/Applications/Blender.eep"}"#,
        );
        assert!(!failed.ok);
        assert!(
            failed
                .error
                .as_deref()
                .unwrap()
                .starts_with("No connection")
        );
        assert_eq!(failed.app_id.as_deref(), Some("blender"), "still which app");
        // killed before it answered
        let none = added("");
        assert!(!none.ok && none.error.as_deref() == Some("The install did not finish"));
    }

    fn fake_eep(dir: &Path, body: &str) -> PathBuf {
        let eep = dir.join("eep");
        std::fs::write(&eep, format!("#!/bin/sh\n{body}\n")).unwrap();
        crate::props::chmod(&eep, 0o755).unwrap();
        eep
    }

    #[test]
    fn add_hands_over_eeps_line() {
        let dir = tempfile::tempdir().unwrap();
        let eep = fake_eep(
            dir.path(),
            r#"[ "$1" = add ] && printf '{"ok":true,"id":"x","card":"%s"}\n' "$2""#,
        );
        let card = dir.path().join("X.eep");
        std::fs::write(&card, "id = \"x\"\nname = \"X\"\n").unwrap();
        let (tx, rx) = mpsc::channel();
        add_with(&eep, &add_args(&card, None).unwrap(), move |r| {
            tx.send(r).unwrap()
        })
        .unwrap();
        let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(got.ok);
        assert_eq!(got.card.as_deref(), card.to_str());
        assert_eq!(
            add(&dir.path().join("Gone.eep"), None, |_| {}),
            Err("It no longer exists".into())
        );
    }

    #[test]
    fn activity_changes_are_emitted_once_each() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("eep/activity.json");
        let got = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
        let sink = got.clone();
        watch_activity_at(
            file.clone(),
            Arc::new(move |name, v| {
                assert_eq!(name, "eep-activity");
                sink.lock().unwrap().push(v);
            }),
        );
        let wait = |n: usize| {
            for _ in 0..100 {
                if got.lock().unwrap().len() >= n {
                    return;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            panic!("{n} events expected, got {:?}", got.lock().unwrap());
        };
        // as eep writes it: a temp file renamed into place
        let write = |text: &str| {
            let tmp = file.with_file_name(".activity.json.tmp");
            std::fs::write(&tmp, text).unwrap();
            std::fs::rename(&tmp, &file).unwrap();
        };
        // the folder has to be there before the first write (the watcher makes it)
        for _ in 0..100 {
            if file.parent().unwrap().is_dir() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(100));
        let me = std::process::id();
        let entry = |done: u32| {
            format!(
                r#"{{"eep_activity":0,"updated":1,"apps":[{{"id":"a","name":"A","what":"install","state":"downloading","done":{done},"total":100,"pid":{me}}}]}}"#
            )
        };
        write(&entry(10));
        wait(1);
        assert_eq!(got.lock().unwrap()[0][0]["done"], 10);
        // the same again: nothing new to say
        write(&entry(10));
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(got.lock().unwrap().len(), 1);
        write(&entry(55));
        wait(2);
        // done: eep removes the file
        std::fs::remove_file(&file).unwrap();
        wait(3);
        assert_eq!(got.lock().unwrap()[2], serde_json::json!([]));
    }
}
