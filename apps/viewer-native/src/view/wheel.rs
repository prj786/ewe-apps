//! Wheel input as steps (`lib/wheel.ts`' `wheelStepper`): a mouse wheel's
//! notch is one step; a touchpad's stream of small deltas is one step per
//! `threshold` px travelled — or, with `once`, a single step per swipe (a page
//! turn) until the swipe has been still for a moment. Treating every event as a
//! step flipped a comic a page per event of one swipe.

use std::time::{Duration, Instant};

use ewe::iced::mouse::ScrollDelta;

/// A swipe still for this long has ended (`wheel.ts`: 180 ms).
const STILL: Duration = Duration::from_millis(180); // ewe-lint: allow

#[derive(Debug, Clone)]
pub struct Stepper {
    threshold: f32,
    once: bool,
    travelled: f32,
    last: Option<Instant>,
    spent: bool,
}

impl Stepper {
    /// One page per notch or per swipe (`wheelStepper({ once: true })`).
    pub fn pages() -> Stepper {
        Stepper {
            threshold: 60.0,
            once: true,
            travelled: 0.0,
            last: None,
            spent: false,
        }
    }

    /// One step per notch or per 50 px of a swipe (`wheelStepper({ threshold: 50 })`:
    /// the PDF's Ctrl+wheel zoom).
    pub fn zoom() -> Stepper {
        Stepper {
            threshold: 50.0,
            once: false,
            travelled: 0.0,
            last: None,
            spent: false,
        }
    }

    /// `1` = down (the next page), `-1` = up, `0` = not yet.
    pub fn step(&mut self, delta: ScrollDelta, now: Instant) -> i32 {
        let (dy, notch) = match delta {
            // iced: a wheel turned down is a negative y
            ScrollDelta::Lines { y, .. } => (-y, true),
            ScrollDelta::Pixels { y, .. } => (-y, false),
        };
        let dir = if dy > 0.0 {
            1
        } else if dy < 0.0 {
            -1
        } else {
            return 0;
        };
        if notch {
            self.travelled = 0.0;
            self.spent = false;
            self.last = Some(now);
            return dir;
        }
        if self.last.is_none_or(|l| now.duration_since(l) > STILL) {
            self.travelled = 0.0;
            self.spent = false;
        }
        self.last = Some(now);
        if self.once && self.spent {
            return 0;
        }
        if self.travelled.signum() != dy.signum() {
            self.travelled = 0.0;
        }
        self.travelled += dy;
        if self.travelled.abs() < self.threshold {
            return 0;
        }
        self.travelled = 0.0;
        self.spent = true;
        dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zoom_swipe_steps_every_fifty_pixels() {
        let mut s = Stepper::zoom();
        let t = Instant::now();
        assert_eq!(s.step(ScrollDelta::Lines { x: 0.0, y: 1.0 }, t), -1);
        let mut steps = 0;
        for i in 0..25 {
            steps += s.step(
                ScrollDelta::Pixels { x: 0.0, y: -8.0 },
                t + Duration::from_millis(500 + i * 10),
            );
        }
        // 200 px in 8 px events: a step each time 50 px are passed (the count starts
        // again at each step, as wheel.ts does: 56, 112, 168) — not one per event,
        // not one per swipe
        assert_eq!(steps, 3);
    }

    #[test]
    fn a_notch_is_a_page_and_a_swipe_is_one() {
        let mut s = Stepper::pages();
        let t = Instant::now();
        assert_eq!(s.step(ScrollDelta::Lines { x: 0.0, y: -1.0 }, t), 1);
        assert_eq!(s.step(ScrollDelta::Lines { x: 0.0, y: 1.0 }, t), -1);
        // a touchpad swipe of many small deltas: one page
        let mut turns = 0;
        for i in 0..40 {
            turns += s.step(
                ScrollDelta::Pixels { x: 0.0, y: -8.0 },
                t + Duration::from_millis(500 + i * 10),
            );
        }
        assert_eq!(turns, 1);
        // still for a moment, then another swipe: another page
        let later = t + Duration::from_secs(2);
        let mut more = 0;
        for i in 0..20 {
            more += s.step(
                ScrollDelta::Pixels { x: 0.0, y: -8.0 },
                later + Duration::from_millis(i * 10),
            );
        }
        assert_eq!(more, 1);
    }
}
