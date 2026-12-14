//! "Send to <phone>" (the unmerged Tauri branch `feat/send-to-phone`, f979da3; a copy of
//! ewe Files' `services/phone.rs`, which has no toolkit in it either):
//! the phones ewe Mobile can reach, and sending files to one, through the
//! `ewe-mobile` CLI (`--status`, `--send`; one JSON line, exit 0). Run as argv,
//! never through a shell, with a time limit, always off the UI thread.
//!
//! A phone is offered only when it is paired **and** in reach, and only while
//! `ewe-mobile` is on `PATH`. The menus ask [`status`] when they open and show
//! the last answer: the first menu after start-up may have none yet.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

/// The CLI both calls go to.
const TOOL: &str = "ewe-mobile";
/// `--status` asks the daemon, which answers from memory.
const STATUS_LIMIT: Duration = Duration::from_secs(6);
/// A send waits for the phone to take the files.
const SEND_LIMIT: Duration = Duration::from_secs(90);
/// More than this in one go is not "send to my phone".
const MAX_PATHS: usize = 200;

/// A paired phone that is in reach now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone {
    pub id: String,
    pub name: String,
}

/// What a send came to, for the toast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendOutcome {
    pub ok: bool,
    pub name: String,
    pub sent: usize,
    pub failed: usize,
    /// The verb's own words on failure (empty when it all went).
    pub message: String,
}

impl SendOutcome {
    fn failure(message: impl Into<String>) -> Self {
        SendOutcome {
            ok: false,
            name: String::new(),
            sent: 0,
            failed: 0,
            message: message.into(),
        }
    }
}

fn one_line(text: &str, limit: usize) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

/// A device id as kdeconnectd writes it: letters, digits, underscore.
fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `ewe-mobile --status` → the phones that are paired and in reach.
pub fn parse_status(json: &str) -> Vec<Phone> {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let flag = |d: &Value, key: &str| d.get(key).and_then(Value::as_bool).unwrap_or(false);
    v.get("devices")
        .and_then(Value::as_array)
        .map(|devices| {
            devices
                .iter()
                .filter(|d| flag(d, "paired") && flag(d, "reachable"))
                .filter_map(|d| {
                    let id = d.get("id")?.as_str()?;
                    if !id_ok(id) {
                        return None;
                    }
                    let name = one_line(d.get("name").and_then(Value::as_str).unwrap_or(""), 64);
                    Some(Phone {
                        id: id.to_string(),
                        name: if name.is_empty() {
                            "your phone".into()
                        } else {
                            name
                        },
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `ewe-mobile --send …` → what to tell the person.
pub fn parse_send(json: &str) -> SendOutcome {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return SendOutcome::failure("ewe Mobile gave no answer");
    };
    let text = |key: &str| v.get(key).and_then(Value::as_str).map(|s| one_line(s, 200));
    if v.get("ok").and_then(Value::as_bool) != Some(true) {
        let message = text("message")
            .filter(|m| !m.is_empty())
            .or_else(|| text("error").filter(|m| !m.is_empty()))
            .unwrap_or_else(|| "Could not send".into());
        return SendOutcome::failure(message);
    }
    let count = |key: &str| v.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    let failed = count("failed");
    let message = if failed == 0 {
        String::new()
    } else {
        v.get("failed")
            .and_then(Value::as_array)
            .and_then(|f| f.first())
            .and_then(|f| f.get("error"))
            .and_then(Value::as_str)
            .map(|e| one_line(e, 200))
            .unwrap_or_default()
    };
    SendOutcome {
        ok: true,
        name: text("name").unwrap_or_default(),
        sent: count("sent"),
        failed,
        message,
    }
}

fn on_path() -> Option<PathBuf> {
    crate::support::find_on_path(TOOL)
}

/// Run `tool args…` and return its stdout, killing it when `limit` passes.
fn run(tool: &Path, args: &[String], limit: Duration) -> Result<String, String> {
    let mut child = Command::new(tool)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdout = child.stdout.take().ok_or("no output")?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stdout.by_ref().take(1 << 20).read_to_string(&mut out);
        out
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            // a worker thread waiting on a child process, not the UI's clock
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)), // ewe-lint: allow
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err("timed out".into());
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    reader.join().map_err(|_| "no output".to_string())
}

/// The phones in reach now (`ewe-mobile --status`); none without ewe Mobile.
/// Blocks up to a few seconds: call it in a `blocking` task.
pub fn status() -> Vec<Phone> {
    on_path()
        .and_then(|tool| run(&tool, &["--status".into()], STATUS_LIMIT).ok())
        .map(|json| parse_status(&json))
        .unwrap_or_default()
}

/// Send these files (absolute paths) to the phone `device`. Blocks until the
/// phone took them (or a minute and a half): call it in a `blocking` task.
pub fn send(device: &str, paths: &[PathBuf]) -> SendOutcome {
    if !id_ok(device) {
        return SendOutcome::failure("That phone is not known");
    }
    if paths.is_empty() || paths.len() > MAX_PATHS || paths.iter().any(|p| !p.is_absolute()) {
        return SendOutcome::failure("Nothing to send");
    }
    let Some(tool) = on_path() else {
        return SendOutcome::failure("ewe Mobile is not installed");
    };
    let mut args = vec!["--send".to_string()];
    args.extend(paths.iter().map(|p| p.to_string_lossy().into_owned()));
    args.push("--device".into());
    args.push(device.into());
    match run(&tool, &args, SEND_LIMIT) {
        Ok(json) => parse_send(&json),
        Err(e) if e == "timed out" => SendOutcome::failure("The phone did not answer in time"),
        Err(e) => SendOutcome::failure(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = r#"{"devices":[
      {"id":"aa11","name":"Pixel 10 Pro XL","paired":true,"reachable":true,"type":"phone"},
      {"id":"bb22","name":"Old phone","paired":true,"reachable":false,"type":"phone"},
      {"id":"cc33","name":"Stranger","paired":false,"reachable":true,"type":"phone"},
      {"id":"../x","name":"Evil","paired":true,"reachable":true},
      {"id":"dd44","name":"  Tab\nlet  ","paired":true,"reachable":true,"type":"tablet"}],
      "installed":true,"ok":true}"#;

    #[test]
    fn only_paired_and_in_reach() {
        let p = parse_status(STATUS);
        assert_eq!(
            p,
            vec![
                Phone {
                    id: "aa11".into(),
                    name: "Pixel 10 Pro XL".into()
                },
                Phone {
                    id: "dd44".into(),
                    name: "Tab let".into()
                },
            ]
        );
        assert!(parse_status("not json").is_empty());
        assert!(parse_status(r#"{"devices":[]}"#).is_empty());
    }

    #[test]
    fn sends_say_what_happened() {
        let o = parse_send(
            r#"{"ok":true,"device":"aa11","name":"Pixel","sent":["/a","/b"],"failed":[{"target":"/c","error":"not-a-file"}]}"#,
        );
        assert!(o.ok);
        assert_eq!((o.sent, o.failed), (2, 1));
        assert_eq!(o.message, "not-a-file");
        let o = parse_send(r#"{"ok":false,"error":"away","message":"Pixel is not in reach"}"#);
        assert_eq!(o.message, "Pixel is not in reach");
        assert!(!parse_send("garbage").ok);
    }

    #[test]
    fn bad_input_runs_nothing() {
        assert!(!send("../x", &[PathBuf::from("/a")]).ok);
        assert!(!send("aa11", &[]).ok);
        assert!(!send("aa11", &[PathBuf::from("relative")]).ok);
    }
}
