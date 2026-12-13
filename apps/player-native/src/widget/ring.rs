//! 0.8.1's one spinner: `.vp-spinner` (a video waiting for data, a failure being
//! explained) and `.vp-getting-spin` ("Getting the video…") are the same ring — a
//! `control-xl` circle, its track `neutral-0` at 25 %, a quarter of it in `accent` (the
//! CSS `border-top`), one turn per four `dur-slow` (three times slower under Reduce
//! motion, as libewe's spinner). White over the black stage in both themes.

use ewe::Element;
use ewe::iced::Radians;
use ewe::iced::widget::canvas::{Path, Stroke, path::Arc};
use ewe::motion::{self, WhenReduced};
use ewe::theme::{Theme, color};

use crate::style;

pub fn ring<'a, M: 'a>() -> Element<'a, M> {
    let tk = ewe::theme::tokens();
    let period = motion::loop_period(tk.motion.slow() * 4, WhenReduced::Slower);
    motion::looping(period, |frame, th: &Theme, phase| {
        let t = th.tokens();
        let width = t.shape.border_2;
        let center = frame.center();
        let radius = (frame.width().min(frame.height()) - width) / 2.0;
        frame.stroke(
            &Path::circle(center, radius),
            Stroke::default()
                .with_width(width)
                .with_color(style::mix(t.color.neutral_0, 0.25)),
        );
        // at rest the top quarter, -135° … -45°
        let start = -std::f32::consts::PI * 0.75 + phase * std::f32::consts::TAU;
        let arc = Path::new(|b| {
            b.arc(Arc {
                center,
                radius,
                start_angle: Radians(start),
                end_angle: Radians(start + std::f32::consts::FRAC_PI_2),
            });
        });
        frame.stroke(
            &arc,
            Stroke::default()
                .with_width(width)
                .with_color(color(t.color.accent)),
        );
    })
    .square(tk.size.control_xl)
    .into()
}
