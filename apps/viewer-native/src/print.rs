//! Print… (Ctrl+P): the ONE way out to a printer, for every view that prints —
//! a file handed to the print portal (`org.freedesktop.portal.Print`:
//! `PreparePrint` shows the print dialog, `Print` sends the file by
//! descriptor).
//!
//! - A PDF prints itself: no page is drawn into pixels, the printer gets the
//!   document's own text and vectors (0.8.1 drew every page at 150 dpi into
//!   the web page and called `window.print()`). With filled fields the printer
//!   gets a copy with them, written by poppler.
//! - A Word document's pages are painted at 150 dpi into a small PDF
//!   (`view::office::print`, 0.8.1's `window.print()` printed the page).
//!
//! A copy is a private file (0600, created new, under `$XDG_RUNTIME_DIR`)
//! removed when the print is handed over or given up ([`PrintCopy`]'s drop).
//!
//! Tests and the `--shot=` scenes never print: [`refuse_all`] (and the
//! `EWE_VIEWER_NO_PRINT` variable) make [`print`] answer [`REFUSED`] before
//! anything reaches the session bus.

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use futures_lite::StreamExt;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const PRINT: &str = "org.freedesktop.portal.Print";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// The words a refused print says (tests, scenes).
pub const REFUSED: &str = "Printing is off here";

static REFUSE: AtomicBool = AtomicBool::new(false);

/// No print from this process reaches the portal (tests, `--shot=` scenes).
pub fn refuse_all() {
    REFUSE.store(true, Ordering::SeqCst);
}

/// Whether printing is refused here.
pub fn refused() -> bool {
    REFUSE.load(Ordering::SeqCst) || std::env::var_os("EWE_VIEWER_NO_PRINT").is_some()
}

/// The private copy a print with filled fields reads; removed when dropped.
#[derive(Debug)]
pub struct PrintCopy {
    path: PathBuf,
}

impl PrintCopy {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PrintCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A new private file for a print copy: 0600, created (never an existing
/// one), in the session's runtime directory (else the temp directory).
pub fn private_copy() -> Result<(PrintCopy, File), String> {
    use std::os::unix::fs::OpenOptionsExt;
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let path = dir.join(format!(
        "ewe-viewer-print-{}-{}.pdf",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| e.to_string())?;
    Ok((PrintCopy { path }, file))
}

fn token() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!(
        "eweviewer{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

fn rule(path: &str) -> Result<MatchRule<'static>, String> {
    Ok(MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(REQUEST)
        .and_then(|b| b.member("Response"))
        .and_then(|b| b.path(path.to_string()))
        .map_err(|e| e.to_string())?
        .build()
        .into_owned())
}

/// The portal's Request/Response: listen where the answer will come before
/// calling, call, wait for the one `Response` (0 done, 1 cancelled, 2 failed).
async fn request<B>(
    conn: &Connection,
    method: &str,
    token: &str,
    body: &B,
) -> Result<(u32, HashMap<String, OwnedValue>), String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let sender = conn
        .unique_name()
        .map(|n| n.as_str().trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default();
    let predicted = format!("{PATH}/request/{sender}/{token}");
    let e = |e: zbus::Error| e.to_string();
    let mut stream = MessageStream::for_match_rule(rule(&predicted)?, conn, Some(4))
        .await
        .map_err(e)?;
    let reply = conn
        .call_method(Some(DESTINATION), PATH, Some(PRINT), method, body)
        .await
        .map_err(e)?;
    let handle: OwnedObjectPath = reply.body().deserialize().map_err(e)?;
    if handle.as_str() != predicted {
        stream = MessageStream::for_match_rule(rule(handle.as_str())?, conn, Some(4))
            .await
            .map_err(e)?;
    }
    let msg = stream
        .next()
        .await
        .ok_or("the print dialog went without an answer")?
        .map_err(e)?;
    msg.body().deserialize().map_err(e)
}

/// Print `file` (a PDF) through the portal: the print dialog, then the file
/// by descriptor. `Ok(false)` = the person cancelled. `copy` (the filled
/// copy, when that is what `file` is) is removed when this returns.
pub async fn print(title: String, file: PathBuf, copy: Option<PrintCopy>) -> Result<bool, String> {
    let _copy = copy;
    if refused() {
        return Err(REFUSED.into());
    }
    use std::os::fd::AsFd;
    let pdf = File::open(&file).map_err(|e| e.to_string())?;
    let conn = Connection::session().await.map_err(|e| e.to_string())?;
    type Options<'a> = HashMap<&'static str, Value<'a>>;
    let first = token();
    let mut o: Options<'_> = HashMap::new();
    o.insert("handle_token", Value::from(first.clone()));
    o.insert("modal", Value::from(true));
    let empty: Options<'_> = HashMap::new();
    let (code, results) = request(
        &conn,
        "PreparePrint",
        &first,
        &("", title.as_str(), &empty, &empty, &o),
    )
    .await?;
    match code {
        0 => {}
        1 => return Ok(false),
        _ => return Err("the print dialog failed".into()),
    }
    let job = results
        .get("token")
        .and_then(|v| u32::try_from(v).ok())
        .ok_or("the print dialog gave no job")?;
    let second = token();
    let mut o: Options<'_> = HashMap::new();
    o.insert("handle_token", Value::from(second.clone()));
    o.insert("modal", Value::from(true));
    o.insert("token", Value::from(job));
    let fd = zbus::zvariant::Fd::from(pdf.as_fd());
    let (code, _) = request(&conn, "Print", &second, &("", title.as_str(), fd, &o)).await?;
    match code {
        0 => Ok(true),
        1 => Ok(false),
        _ => Err("the printer did not take it".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_print_copy_is_private_and_goes_away() {
        use std::os::unix::fs::PermissionsExt;
        let (copy, file) = private_copy().unwrap();
        drop(file);
        let mode = std::fs::metadata(copy.path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let path = copy.path().to_path_buf();
        drop(copy);
        assert!(!path.exists());
    }
}
