//! One job of the queue as the back end last reported it (`op-progress`, the
//! files-core `Progress` read back from its JSON), and what the panel says of
//! it (`detail()` and the bar's fraction in `ops-panel.tsx`).

use ewe_files_core::ops::OpKind;
use serde::Deserialize;

use crate::model::format::format_bytes;

/// A name clash the job waits on (`Conflict`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clash {
    pub source: String,
    pub dest: String,
    pub source_size: u64,
    pub dest_size: u64,
    pub source_mtime: i64,
    pub dest_mtime: i64,
    pub dir: bool,
}

/// What the job is doing (`OpState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Queued,
    Running,
    Paused,
    Waiting,
    Done,
    Failed,
    Cancelled,
}

impl JobState {
    /// Done, failed or stopped: nothing more will happen to it.
    pub fn finished(self) -> bool {
        matches!(
            self,
            JobState::Done | JobState::Failed | JobState::Cancelled
        )
    }
}

/// One job (`OpProgress`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: u64,
    pub kind: OpKind,
    pub window: String,
    pub state: JobState,
    pub label: String,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub total_items: u64,
    pub done_items: u64,
    pub current: String,
    pub speed: u64,
    pub eta: Option<u64>,
    pub error: Option<String>,
    pub conflict: Option<Clash>,
    pub results: Vec<String>,
    pub undoable: bool,
}

/// The tint of a job's bar (`status` of the kit's ProgressBar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarTone {
    Accent,
    Success,
    Warning,
    Danger,
}

impl Job {
    /// An `op-progress` payload.
    pub fn from_payload(payload: &serde_json::Value) -> Option<Job> {
        serde_json::from_value(payload.clone()).ok()
    }

    /// How far the bar is filled, 0–1; `None` draws the indeterminate sweep.
    pub fn fraction(&self) -> Option<f32> {
        if self.state == JobState::Queued {
            return None;
        }
        if self.total_bytes > 0 {
            return Some((self.done_bytes as f64 / self.total_bytes as f64) as f32);
        }
        if self.total_items > 0 {
            return Some((self.done_items as f64 / self.total_items as f64) as f32);
        }
        (self.state == JobState::Done).then_some(1.0)
    }

    pub fn tone(&self) -> BarTone {
        match self.state {
            JobState::Failed => BarTone::Danger,
            JobState::Paused | JobState::Waiting => BarTone::Warning,
            JobState::Done => BarTone::Success,
            _ => BarTone::Accent,
        }
    }

    /// The line under the bar (`detail(op)`).
    pub fn detail(&self) -> String {
        use ewe::tr;
        match self.state {
            JobState::Queued => tr!("files-op-queued"),
            JobState::Waiting => tr!("files-op-waiting"),
            JobState::Done if self.total_bytes > 0 => {
                tr!("files-op-done-bytes", size = format_bytes(self.total_bytes))
            }
            JobState::Done => tr!("files-op-done-items", count = self.done_items),
            JobState::Failed => self.error.clone().unwrap_or_else(|| tr!("files-op-failed")),
            JobState::Cancelled => tr!("files-op-stopped"),
            JobState::Paused | JobState::Running => {
                let mut parts = Vec::new();
                if self.total_bytes > 0 {
                    parts.push(tr!(
                        "files-op-of",
                        done = format_bytes(self.done_bytes),
                        total = format_bytes(self.total_bytes)
                    ));
                } else if self.total_items > 0 {
                    parts.push(tr!(
                        "files-op-of",
                        done = self.done_items.to_string(),
                        total = self.total_items.to_string()
                    ));
                }
                if self.state == JobState::Paused {
                    parts.push(tr!("files-op-paused"));
                } else {
                    if self.speed > 0 {
                        parts.push(tr!("files-op-speed", speed = format_bytes(self.speed)));
                    }
                    if let Some(eta) = self.eta.filter(|e| *e > 0) {
                        parts.push(tr!("files-op-left", time = time_span(eta)));
                    }
                }
                parts.join(" · ")
            }
        }
    }

    /// The file being worked on, shown at the right of the detail line while
    /// the job runs or is paused.
    pub fn current_name(&self) -> Option<String> {
        (!self.current.is_empty() && matches!(self.state, JobState::Running | JobState::Paused))
            .then(|| crate::model::format::base_name(std::path::Path::new(&self.current)))
    }
}

/// `formatTimeSpan`: "8s", "12 min", "1 h 5 min".
pub fn time_span(seconds: u64) -> String {
    use ewe::tr;
    if seconds < 60 {
        return tr!("files-span-seconds", n = seconds.max(1));
    }
    let minutes = (seconds as f64 / 60.0).round() as u64;
    if minutes < 60 {
        return tr!("files-span-minutes", n = minutes);
    }
    tr!("files-span-hours", h = minutes / 60, m = minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(state: &str) -> serde_json::Value {
        serde_json::json!({
            "id": 3, "kind": "copy", "window": "w", "state": state,
            "label": "Copying “archlinux-2026.11.iso” to “Documents”",
            "totalBytes": 1_468_006_400u64, "doneBytes": 186_000_000u64,
            "totalItems": 1, "doneItems": 0, "current": "/h/archlinux-2026.11.iso",
            "speed": 0, "eta": null, "error": null, "conflict": null,
            "results": [], "undoable": false, "started": 0
        })
    }

    #[test]
    fn reads_the_back_ends_progress() {
        crate::i18n();
        let job = Job::from_payload(&payload("paused")).expect("parses");
        assert_eq!(job.kind, OpKind::Copy);
        assert_eq!(job.state, JobState::Paused);
        assert_eq!(job.detail(), "186 MB of 1.5 GB · paused");
        assert_eq!(job.current_name().as_deref(), Some("archlinux-2026.11.iso"));
        assert_eq!(job.tone(), BarTone::Warning);
        assert!((job.fraction().unwrap() - 0.1267).abs() < 0.001);
    }

    #[test]
    fn a_running_job_says_its_speed_and_time_left() {
        crate::i18n();
        let mut job = Job::from_payload(&payload("running")).unwrap();
        job.speed = 120_000_000;
        job.eta = Some(11);
        assert_eq!(job.detail(), "186 MB of 1.5 GB · 120 MB/s · 11s left");
        job.state = JobState::Done;
        assert_eq!(job.detail(), "1.5 GB · done");
        job.total_bytes = 0;
        job.done_items = 1;
        assert_eq!(job.detail(), "1 item · done");
        job.done_items = 4;
        assert_eq!(job.detail(), "4 items · done");
        job.state = JobState::Queued;
        assert_eq!(job.fraction(), None);
    }

    #[test]
    fn time_spans_read_like_the_old_ones() {
        crate::i18n();
        assert_eq!(time_span(0), "1s");
        assert_eq!(time_span(42), "42s");
        assert_eq!(time_span(600), "10 min");
        assert_eq!(time_span(3900), "1 h 5 min");
    }
}
