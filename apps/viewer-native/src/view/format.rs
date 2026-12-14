//! Words for sizes, times and zooms (`@ewe/shared` format.ts, `views/types.ts`).

/// "725 B", "2.2 KB", "35.8 KB", "274 KB", "16.7 MB" (decimal units, as Files writes them).
pub fn bytes(n: u64) -> String {
    if n < 1000 {
        return format!("{n} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut v = n as f64 / 1000.0;
    let mut u = 0;
    while v >= 1000.0 && u < units.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    if v < 100.0 {
        format!("{:.1} {}", (v * 10.0).round() / 10.0, units[u])
    } else {
        format!("{} {}", v.round(), units[u])
    }
}

/// "Just now", "5 min ago", "8 h ago", "Yesterday", "Fri", "Dec 1" (`timeAgo`).
pub fn time_ago(ms: i64, now_ms: i64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let secs = ((now_ms - ms).max(0)) / 1000;
    if secs < 60 {
        return "Just now".into();
    }
    if secs < 3600 {
        return format!("{} min ago", secs / 60);
    }
    let (Some(then), Some(now)) = (
        Local.timestamp_millis_opt(ms).single(),
        Local.timestamp_millis_opt(now_ms).single(),
    ) else {
        return String::new();
    };
    let days = (now.date_naive() - then.date_naive()).num_days();
    if days == 0 {
        return format!("{} h ago", secs / 3600);
    }
    if days <= 1 {
        return "Yesterday".into();
    }
    if days < 7 {
        return then.format("%a").to_string();
    }
    if then.year() == now.year() {
        then.format("%b %-d").to_string()
    } else {
        then.format("%b %-d, %Y").to_string()
    }
}

/// Zoom steps shared by the PDF, picture and comic views (percent).
pub const ZOOM_STEPS: [u32; 17] = [
    25, 33, 50, 67, 75, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500, 800,
];

/// The next zoom step up (`delta` 1) or down (-1) from `current` (a factor).
pub fn zoom_step(current: f32, delta: i32) -> f32 {
    let pct = (current * 100.0).round();
    if delta > 0 {
        ZOOM_STEPS
            .iter()
            .find(|s| **s as f32 > pct + 0.5)
            .copied()
            .unwrap_or(800) as f32
            / 100.0
    } else {
        ZOOM_STEPS
            .iter()
            .rev()
            .find(|s| (**s as f32) < pct - 0.5)
            .copied()
            .unwrap_or(25) as f32
            / 100.0
    }
}

/// "156%".
pub fn percent(scale: f32) -> String {
    format!("{}%", (scale * 100.0).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_steps_and_times() {
        assert_eq!(bytes(725), "725 B");
        assert_eq!(bytes(2197), "2.2 KB");
        assert_eq!(bytes(35848), "35.8 KB");
        assert_eq!(bytes(273744), "274 KB");
        assert_eq!(zoom_step(1.0, 1), 1.1);
        assert_eq!(zoom_step(1.0, -1), 0.9);
        assert_eq!(zoom_step(8.0, 1), 8.0);
        assert_eq!(zoom_step(0.2, -1), 0.25);
        assert_eq!(percent(1.556), "156%");
        let now = 1_765_620_000_000;
        assert_eq!(time_ago(now - 30_000, now), "Just now");
        assert_eq!(time_ago(now - 5 * 60_000, now), "5 min ago");
    }
}
