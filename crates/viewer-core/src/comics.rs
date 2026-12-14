//! Comic book archives: which entries are pages, in what order, and how to get one out.
//! CBZ (zip) is read in-process; CBR, CB7 and CBT go through `bsdtar`, then `7z`,
//! then `unar` (whichever is installed and understands the file).

use std::cmp::Ordering;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

const PAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "avif", "bmp", "tif", "tiff", "jxl",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComicListing {
    /// entry names in reading order
    pub pages: Vec<String>,
    /// "zip", "bsdtar", "7z" or "unar": how the pages are read
    pub source: String,
}

/// Natural order: digit runs compare by value ("page 2" < "page 10"), the rest
/// case-insensitively, ties broken by the raw string so the order is total.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut xs = String::new();
                let mut ys = String::new();
                while let Some(c) = ai.peek().copied().filter(char::is_ascii_digit) {
                    xs.push(c);
                    ai.next();
                }
                while let Some(c) = bi.peek().copied().filter(char::is_ascii_digit) {
                    ys.push(c);
                    bi.next();
                }
                let xs_t = xs.trim_start_matches('0');
                let ys_t = ys.trim_start_matches('0');
                let ord = xs_t.len().cmp(&ys_t.len()).then_with(|| xs_t.cmp(ys_t));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                ai.next();
                bi.next();
                let (lx, ly) = (x.to_lowercase().to_string(), y.to_lowercase().to_string());
                if lx != ly {
                    return lx.cmp(&ly);
                }
            }
        }
    }
}

/// An archive entry that is a page: an image, not a directory, not macOS junk or a
/// hidden file.
pub fn is_page(name: &str) -> bool {
    if name.ends_with('/') || name.starts_with("__MACOSX/") || name.contains("/__MACOSX/") {
        return false;
    }
    let base = name.rsplit('/').next().unwrap_or(name);
    if base.starts_with('.') || base.is_empty() {
        return false;
    }
    let ext = base.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    ext.is_some_and(|e| PAGE_EXTENSIONS.contains(&e.as_str()))
}

/// Keep the pages, in reading order (natural order of the full entry path, so
/// folders stay together and "10.jpg" follows "9.jpg").
pub fn order_pages<I: IntoIterator<Item = String>>(names: I) -> Vec<String> {
    let mut pages: Vec<String> = names.into_iter().filter(|n| is_page(n)).collect();
    pages.sort_by(|a, b| natural_cmp(a, b));
    pages.dedup();
    pages
}

fn looks_like_zip(path: &Path) -> bool {
    let mut magic = [0u8; 2];
    std::fs::File::open(path)
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut magic))
        .map(|()| magic == *b"PK")
        .unwrap_or(false)
}

/// The most one page may be (a crafted archive's page is not read whole).
pub const PAGE_LIMIT: u64 = 64 * 1024 * 1024;
/// The most a listing may be.
const LIST_LIMIT: u64 = 16 * 1024 * 1024;
/// How long a tool may take for one listing or page.
const TOOL_TIME: Duration = Duration::from_secs(30);

fn too_large() -> String {
    "This page is too large to show.".into()
}

/// Read at most `limit` bytes of `r`; more is an error.
fn read_capped(r: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    r.take(limit + 1)
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    if out.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(out)
}

/// Run a tool for its output: at most `limit` bytes of it, within [`TOOL_TIME`]
/// (the tool is stopped past either; its stderr is kept short).
fn run_capped(cmd: &str, args: &[&str], limit: u64) -> Result<Vec<u8>, String> {
    run_limited(cmd, args, limit, TOOL_TIME)
}

/// [`run_capped`] with its own time.
fn run_limited(cmd: &str, args: &[&str], limit: u64, time: Duration) -> Result<Vec<u8>, String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{cmd}: {e}"))?;
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("{cmd} failed"));
    };
    let out = std::thread::spawn(move || read_capped(stdout, limit));
    let err = std::thread::spawn(move || {
        let mut e = Vec::new();
        let _ = stderr.take(64 * 1024).read_to_end(&mut e);
        e
    });
    let deadline = Instant::now() + time;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < deadline && !out.is_finished() => {
                std::thread::sleep(Duration::from_millis(10));
            }
            // past the time, or the output is in (whole or too much): the tool
            // has had its say
            Ok(None) => {
                if out.is_finished() {
                    // give it a moment to exit on its own after its last byte
                    let settle = Instant::now() + Duration::from_millis(500);
                    while Instant::now() < settle {
                        if matches!(child.try_wait(), Ok(Some(_))) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    if let Ok(Some(s)) = child.try_wait() {
                        break Some(s);
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Err(_) => break None,
        }
    };
    // too much output wins over how the tool ended (it dies of SIGPIPE then)
    let bytes = out.join().map_err(|_| format!("{cmd} failed"))??;
    let stderr = err.join().unwrap_or_default();
    let Some(status) = status else {
        return Err(format!("{cmd} took too long"));
    };
    if !status.success() {
        let err = String::from_utf8_lossy(&stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("{cmd} failed")
        } else {
            err
        });
    }
    Ok(bytes)
}

fn run(cmd: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    run_capped(cmd, args, LIST_LIMIT)
}

fn have(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--help")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

/// 7z's `l -slt` output: one `Path = …` line per entry (the first is the archive).
fn parse_7z_listing(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen_header = false;
    for line in text.lines() {
        if line.starts_with("----------") {
            seen_header = true;
            continue;
        }
        if seen_header && let Some(p) = line.strip_prefix("Path = ") {
            out.push(p.to_string());
        }
    }
    out
}

/// Entries of the archive in reading order, plus how they will be read.
pub fn list(path: &Path) -> Result<ComicListing, String> {
    if looks_like_zip(path) {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        let names: Vec<String> = (0..zip.len())
            .filter_map(|i| {
                zip.by_index_raw(i)
                    .ok()
                    .and_then(|f| f.name().ok().map(|n| n.into_owned()))
            })
            .collect();
        return Ok(ComicListing {
            pages: order_pages(names),
            source: "zip".into(),
        });
    }
    let p = path.to_string_lossy();
    if let Ok(out) = run("bsdtar", &["-tf", &p]) {
        let names = String::from_utf8_lossy(&out)
            .lines()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let pages = order_pages(names);
        if !pages.is_empty() {
            return Ok(ComicListing {
                pages,
                source: "bsdtar".into(),
            });
        }
    }
    if have("7z")
        && let Ok(out) = run("7z", &["l", "-slt", "-ba", "--", &p])
    {
        let pages = order_pages(parse_7z_listing(&String::from_utf8_lossy(&out)));
        if !pages.is_empty() {
            return Ok(ComicListing {
                pages,
                source: "7z".into(),
            });
        }
    }
    if have("lsar")
        && let Ok(out) = run("lsar", &["-j", "--", &p])
    {
        let v: serde_json::Value = serde_json::from_slice(&out).map_err(|e| e.to_string())?;
        let names = v["lsarContents"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|i| i["XADFileName"].as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let pages = order_pages(names);
        if !pages.is_empty() {
            return Ok(ComicListing {
                pages,
                source: "unar".into(),
            });
        }
    }
    Err("No pages were found in this archive. Comics in RAR need bsdtar, 7z or unar.".into())
}

/// `name` as a pattern that matches only itself (`\`, `[`, `*`, `?` escaped).
fn glob_escape(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for c in name.chars() {
        if matches!(c, '\\' | '[' | '*' | '?') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The bytes of one page.
pub fn page(path: &Path, name: &str, source: &str) -> Result<Vec<u8>, String> {
    if !is_page(name) {
        return Err("not a page".into());
    }
    let p = path.to_string_lossy();
    match source {
        "zip" => {
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            let entry = zip.by_name(name).map_err(|e| e.to_string())?;
            if entry.size() > PAGE_LIMIT {
                return Err(too_large());
            }
            // the size the archive states is not trusted: the read stops past it
            read_capped(entry, PAGE_LIMIT)
        }
        // bsdtar takes the member name as a pattern: `[Group] Title/001.jpg` matched
        // nothing and every page of such a book failed
        "bsdtar" => run_capped(
            "bsdtar",
            &["-xOf", &p, "--", &glob_escape(name)],
            PAGE_LIMIT,
        ),
        "7z" => run_capped("7z", &["e", "-so", "-ba", "--", &p, name], PAGE_LIMIT),
        "unar" => {
            // a private, unguessable folder (removed when this returns)
            let dir = tempfile_dir()?;
            let out = run(
                "unar",
                &[
                    "-q",
                    "-D",
                    "-o",
                    &dir.path().to_string_lossy(),
                    "--",
                    &p,
                    name,
                ],
            );
            out.and_then(|_| {
                let base = name.rsplit('/').next().unwrap_or(name);
                let f = std::fs::File::open(dir.path().join(base)).map_err(|e| e.to_string())?;
                read_capped(f, PAGE_LIMIT)
            })
        }
        _ => Err("unknown source".into()),
    }
}

/// A new private folder (0700, a random name, created — never an existing
/// one) in the session's runtime folder, else the temp folder.
fn tempfile_dir() -> Result<tempfile::TempDir, String> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    use std::os::unix::fs::PermissionsExt;
    tempfile::Builder::new()
        .prefix("ewe-viewer-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(base)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_never_read_past_the_limit() {
        // the review's CBZ: a 300 MB page was read whole (with_capacity of what
        // the archive said, then read_to_end). Small here: the cap is the point.
        let data = vec![0u8; 4096];
        assert_eq!(read_capped(&data[..], 4096).unwrap().len(), 4096);
        assert_eq!(read_capped(&data[..], 4095), Err(too_large()));
        // an archive's page past PAGE_LIMIT says so without reading it
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("big.cbz");
        {
            let f = std::fs::File::create(&p).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let o = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .large_file(true);
            z.start_file("001.jpg", o).unwrap();
            // 65 MB of zeros compresses to ~64 KB on disk
            let chunk = vec![0u8; 1024 * 1024];
            for _ in 0..65 {
                std::io::Write::write_all(&mut z, &chunk).unwrap();
            }
            z.finish().unwrap();
        }
        assert!(std::fs::metadata(&p).unwrap().len() < 1024 * 1024);
        assert_eq!(page(&p, "001.jpg", "zip"), Err(too_large()));
    }

    #[test]
    fn a_tool_is_stopped_past_its_limit_and_its_time() {
        // `yes` never stops writing: the output limit stops it
        if Command::new("yes").arg("--version").output().is_err() {
            return;
        }
        let t = Instant::now();
        assert_eq!(run_capped("yes", &["page"], 1024 * 1024), Err(too_large()));
        assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
        // a tool that hangs is stopped at its time
        let t = Instant::now();
        assert_eq!(
            run_limited("sleep", &["20"], 16, Duration::from_millis(300)),
            Err("sleep took too long".into())
        );
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        // a tool that answers is read whole
        assert_eq!(run_capped("printf", &["abc"], 16).unwrap(), b"abc");
        // a failing tool says why
        assert!(
            run_capped("sh", &["-c", "echo nope >&2; exit 3"], 16)
                .unwrap_err()
                .contains("nope")
        );
    }

    #[test]
    fn unar_gets_a_private_folder() {
        use std::os::unix::fs::PermissionsExt;
        let a = tempfile_dir().unwrap();
        let b = tempfile_dir().unwrap();
        assert_ne!(a.path(), b.path());
        let mode = std::fs::metadata(a.path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        let gone = a.path().to_path_buf();
        drop(a);
        assert!(!gone.exists());
    }

    #[test]
    fn a_page_name_is_escaped_for_bsdtar() {
        assert_eq!(
            glob_escape("[Group] Title/001.jpg"),
            "\\[Group] Title/001.jpg"
        );
        assert_eq!(glob_escape("what?*.png"), "what\\?\\*.png");
        assert_eq!(glob_escape("plain/01.jpg"), "plain/01.jpg");
        // the real thing, when bsdtar is here: a page under a folder with brackets
        if std::process::Command::new("bsdtar")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("[Group] Title");
        std::fs::create_dir(&inner).unwrap();
        std::fs::write(inner.join("001.jpg"), b"\xff\xd8page").unwrap();
        let book = dir.path().join("book.cbt");
        let made = std::process::Command::new("bsdtar")
            .arg("-cf")
            .arg(&book)
            .arg("-C")
            .arg(dir.path())
            .arg("[Group] Title")
            .status()
            .unwrap();
        assert!(made.success());
        let bytes = page(&book, "[Group] Title/001.jpg", "bsdtar").unwrap();
        assert_eq!(bytes, b"\xff\xd8page");
    }

    #[test]
    fn natural_order_counts_numbers() {
        let mut v = vec![
            "page10.jpg",
            "Page2.jpg",
            "page1.jpg",
            "page 010b.jpg",
            "page 10a.jpg",
            "cover.jpg",
        ];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            // a space sorts before digits, so "page 10a" comes before "page1"
            vec![
                "cover.jpg",
                "page 10a.jpg",
                "page 010b.jpg",
                "page1.jpg",
                "Page2.jpg",
                "page10.jpg",
            ]
        );
        assert_eq!(natural_cmp("a", "a"), Ordering::Equal);
        assert_eq!(natural_cmp("01", "1"), Ordering::Less); // same value, raw tie-break
    }

    #[test]
    fn orders_pages_and_drops_junk() {
        let names = [
            "__MACOSX/._001.jpg",
            "comic/010.jpg",
            "comic/002.JPG",
            "comic/001.png",
            "comic/",
            "comic/.hidden.jpg",
            "comic/ComicInfo.xml",
            "comic/Thumbs.db",
            "comic/002.JPG",
            "bonus/001.webp",
        ]
        .map(String::from);
        assert_eq!(
            order_pages(names),
            vec![
                "bonus/001.webp",
                "comic/001.png",
                "comic/002.JPG",
                "comic/010.jpg",
            ]
        );
    }

    #[test]
    fn parses_7z_listings() {
        let text =
            "7-Zip\n--\nPath = a.cbr\n----------\nPath = 01.jpg\nSize = 1\n\nPath = dir/02.png\n";
        assert_eq!(parse_7z_listing(text), vec!["01.jpg", "dir/02.png"]);
    }

    #[test]
    fn reads_a_cbz() {
        let dir = tempfile::tempdir().unwrap();
        let cbz = dir.path().join("book.cbz");
        {
            let f = std::fs::File::create(&cbz).unwrap();
            let mut w = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in [
                ("10.jpg", b"ten".as_slice()),
                ("2.jpg", b"two"),
                ("notes.txt", b"x"),
            ] {
                w.start_file(name, opts).unwrap();
                std::io::Write::write_all(&mut w, data).unwrap();
            }
            w.finish().unwrap();
        }
        let listing = list(&cbz).unwrap();
        assert_eq!(listing.source, "zip");
        assert_eq!(listing.pages, vec!["2.jpg", "10.jpg"]);
        assert_eq!(page(&cbz, "10.jpg", "zip").unwrap(), b"ten");
        assert!(page(&cbz, "notes.txt", "zip").is_err());
    }
}
